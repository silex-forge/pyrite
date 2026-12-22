//! `kernel-on-silex` : sous Silex, `sbuild build` construit le noyau
//! Basalte entier (`basalte-kernel`, ses 25 unités, son script de
//! construction compris) pour `x86_64-unknown-none` dans la copie de
//! l'espace de travail de Basalte (`/toolchain/essais/basalte-complet`),
//! sans plan de l'hôte, par `/toolchain/bin/rustc` (Cranelift,
//! `global_asm!` par `silex-as`) ; `/toolchain/bin/wild` le lie selon le
//! `linker.ld` du noyau (PHDRS, `--orphan-handling=error`).
//!
//! Puis le noyau est recopié au journal, en base64, ligne par ligne
//! (`k<numéro> <72 octets>`), entre `kernel: <taille> bytes` et
//! `kernel: end <lignes>` : l'hôte le reconstitue, vérifie qu'aucune
//! ligne ne manque, et le démarre (scripts/scenario-noyau-entier.sh). Le
//! lanceur cadence le journal ; une ligne n'est jamais perdue, elle attend.
//!
//! Le scénario attend aussi `sbuild build: exit 0, N built`,
//! `kernel: entry …`, une ligne `kernel: load …` par segment et
//! `measure: …`.

use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};
use std::time::Instant;

/// L'espace de travail (en lecture seule).
const SRC: &str = "/toolchain/essais/basalte-complet";
/// Le dossier de construction, sur le volume de travail (64 Mio).
const TARGET_DIR: &str = "/work/noyau-entier";
const TARGET: &str = "x86_64-unknown-none";
const KERNEL: &str = "/work/noyau-entier/x86_64-unknown-none/release/basalte-kernel";

const SBUILD_QUOTA: u64 = 3400 << 20;
const JOB_QUOTA: u64 = 2400 << 20;
/// Octets du noyau par ligne du journal (96 caractères en base64).
const CHUNK: usize = 72;

fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

fn sbuild(memory: u64, job: u64, link: u64, jobs: u64) -> Result<(bool, String), String> {
    let out = step(
        "sbuild",
        Command::new("/toolchain/bin/sbuild")
            .current_dir(SRC)
            .args([
                "build",
                "--release",
                "-p",
                "basalte-kernel",
                "-j",
                &jobs.to_string(),
            ])
            .args(["--target", TARGET, "--rustc", "/toolchain/bin/rustc"])
            .args(["--target-dir", TARGET_DIR])
            .args(["--link-memory", &link.to_string()])
            // Les options du noyau, celles que `xtask` passe.
            .env("RUSTFLAGS", "-C relocation-model=static")
            .env(
                "CARGO_TARGET_X86_64_UNKNOWN_NONE_LINKER",
                "/toolchain/bin/wild",
            )
            // Le script de construction du noyau, construit pour Silex.
            .env(
                "CARGO_TARGET_X86_64_UNKNOWN_SILEX_LINKER",
                "/toolchain/bin/wild",
            )
            .env("SBUILD_MEMORY", memory.to_string())
            .env("SILEX_CHILD_QUOTA", job.to_string())
            .quota(memory)
            .output(),
    )?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), text))
}

/// Base64 (RFC 4648, avec `=`).
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let n = group
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= group.len() {
                out.push(char::from(DIGITS[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn u16_at(elf: &[u8], at: usize) -> usize {
    elf.get(at..at + 2)
        .map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])))
}

fn u64_at(elf: &[u8], at: usize) -> u64 {
    elf.get(at..at + 8)
        .map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
}

/// Point d'entrée et segments chargés, au journal.
fn describe(elf: &[u8]) {
    println!("kernel: entry {:#x}", u64_at(elf, 0x18));
    let (phoff, size, count) = (
        u64_at(elf, 0x20) as usize,
        u16_at(elf, 0x36),
        u16_at(elf, 0x38),
    );
    for h in (0..count).map(|n| phoff + n * size) {
        if elf.get(h..h + 4) != Some(&[1, 0, 0, 0]) {
            continue;
        }
        let flags = elf[h + 4];
        println!(
            "kernel: load {:#x} file {:#x} mem {:#x} {}{}{}",
            u64_at(elf, h + 0x10),
            u64_at(elf, h + 0x20),
            u64_at(elf, h + 0x28),
            if flags & 4 != 0 { 'R' } else { '-' },
            if flags & 2 != 0 { 'W' } else { '-' },
            if flags & 1 != 0 { 'X' } else { '-' },
        );
    }
}

fn run() -> Result<(), String> {
    let quota = |n: usize, default: u64| {
        std::env::args()
            .nth(n)
            .and_then(|q| q.parse().ok())
            .unwrap_or(default)
    };
    let (memory, job) = (quota(1, SBUILD_QUOTA), quota(2, JOB_QUOTA));
    let link = quota(3, job / 4);
    // Unités à la fois (`repro-smp` : le même noyau quel que soit l'ordre).
    let jobs = quota(4, 1);

    let start = Instant::now();
    let (ok, said) = sbuild(memory, job, link, jobs)?;
    let built = said
        .lines()
        .filter(|l| l.trim_start().starts_with("Compiling "))
        .count();
    for line in said.lines().filter(|l| l.trim_start().starts_with("Jobs ")) {
        println!("sbuild: {}", line.trim());
    }
    if !ok {
        // Chaque ligne en entier, en morceaux que le journal garde : le
        // message de l'éditeur de liens dépasse souvent 120 caractères.
        for line in said.lines().filter(|l| !l.trim().is_empty()) {
            let chars: Vec<char> = line.chars().collect();
            for (i, piece) in chars.chunks(100).enumerate() {
                let piece: String = piece.iter().collect();
                let mark = if i == 0 { ':' } else { '+' };
                println!("sbuild{mark} {piece}");
            }
        }
        return Err("sbuild build failed".into());
    }
    println!("sbuild build: exit 0, {built} built");
    println!(
        "measure: sbuild build took {} ms",
        start.elapsed().as_millis()
    );

    let elf = step("read the kernel", std::fs::read(KERNEL))?;
    describe(&elf);
    let start = Instant::now();
    println!("kernel: {} bytes", elf.len());
    let mut lines = 0;
    for (n, chunk) in elf.chunks(CHUNK).enumerate() {
        println!("k{n:05} {}", base64(chunk));
        lines += 1;
    }
    println!("kernel: end {lines}");
    println!(
        "measure: kernel copied in {} ms",
        start.elapsed().as_millis()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            eprintln!("bye");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("FAILED {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::base64;

    #[test]
    fn base64_as_rfc_4648() {
        for (raw, coded) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(raw), coded);
        }
    }
}
