//! `kernel-crate-on-silex` : sous Silex, `sbuild` construit pour
//! `x86_64-unknown-none` deux bibliothèques du noyau Basalte,
//! `basalte-frame-alloc` et `basalte-cap`, avec leurs dépendances de
//! l'espace de travail, par `/toolchain/bin/rustc` ; chaque `.rlib`
//! produite doit être identique à l'octet à celle que le `rustc` de
//! l'hôte avec Cranelift (`target/chaine/rustc-hote` : mêmes sources, même
//! moteur, mêmes options de session) a faite sur l'hôte
//! (`/toolchain/essais/attendu`, mis là par `scripts/toolchain-image.sh`).
//!
//! Le scénario attend :
//! - `sbuild: exit 0, N built` puis `kernel crates: N rlibs identical to
//!   the host` ;
//! - `sbuild again: 0 built, N fresh` : la seconde passe ne refait rien
//!   (empreintes de contenu, sous Silex) ;
//! - `measure: sbuild built N crates in … ms`.
//!
//! Une différence est écrite en lignes courtes (`diff at`, puis 32 octets
//! de chaque côté) : le journal de Silex coupe les lignes longues.
//!
//! Les deux côtés passent les mêmes options : `-C relocation-model=static`
//! (le `.cargo/config.toml` de Basalte), `-Zcodegen-backend=cranelift`
//! (l'option, suivie par le hachage de la crate, doit être la même) et
//! le renommage de la racine en `/basalte`.

use std::fs;
use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};
use std::time::Instant;

/// L'espace de travail de Basalte (en lecture seule).
const SRC: &str = "/toolchain/essais/basalte";
/// Les `.rlib` faites sur l'hôte.
const EXPECTED: &str = "/toolchain/essais/attendu";
/// Le dossier de construction (volume inscriptible).
const TARGET_DIR: &str = "/noyau";
const DEPS: &str = "/noyau/x86_64-unknown-none/release/deps";

const SBUILD_QUOTA: u64 = 880 << 20;
const RUSTC_QUOTA: u64 = 640 << 20;

fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

/// Lance `sbuild build` ; rend (construites, à jour).
fn sbuild(quota: u64, rustc_quota: u64) -> Result<(usize, usize), String> {
    let rustflags = format!(
        "-C relocation-model=static -Zcodegen-backend=cranelift --remap-path-prefix={SRC}=/basalte"
    );
    let out = step(
        "sbuild",
        Command::new("/toolchain/bin/sbuild")
            .current_dir(SRC)
            .args(["build", "--target", "x86_64-unknown-none", "--release"])
            .args(["-p", "basalte-frame-alloc", "-p", "basalte-cap"])
            .args(["--plan", "sbuild-plan.json", "--target-dir", TARGET_DIR])
            .args(["--rustc", "/toolchain/bin/rustc"])
            .env("RUSTFLAGS", rustflags)
            .env("RUSTC_BOOTSTRAP", "1")
            .env("SILEX_CHILD_QUOTA", rustc_quota.to_string())
            .quota(quota)
            .output(),
    )?;
    let said = String::from_utf8_lossy(&out.stdout);
    for line in String::from_utf8_lossy(&out.stderr).lines() {
        println!("sbuild: {line}");
    }
    if !out.status.success() {
        for line in said.lines() {
            println!("sbuild: {line}");
        }
        return Err(format!("sbuild: {:?}", out.status));
    }
    let count = |prefix: &str| {
        said.lines()
            .filter(|l| l.trim_start().starts_with(prefix))
            .count()
    };
    Ok((count("Compiling "), count("Fresh ")))
}

fn run() -> Result<(), String> {
    let quota = |n: usize, default: u64| {
        std::env::args()
            .nth(n)
            .and_then(|q| q.parse().ok())
            .unwrap_or(default)
    };
    let (sbuild_quota, rustc_quota) = (quota(1, SBUILD_QUOTA), quota(2, RUSTC_QUOTA));

    let start = Instant::now();
    let (built, fresh) = sbuild(sbuild_quota, rustc_quota)?;
    println!("sbuild: exit 0, {built} built");
    println!(
        "measure: sbuild built {built} crates in {} ms",
        start.elapsed().as_millis()
    );
    if built == 0 || fresh != 0 {
        return Err(format!("first build: {built} built, {fresh} fresh"));
    }

    let mut identical = 0;
    for entry in step("read_dir deps", fs::read_dir(DEPS))? {
        let name = step("entry", entry)?.file_name();
        let name = name.to_string_lossy().into_owned();
        if !name.ends_with(".rlib") {
            continue;
        }
        let ours = step("read rlib", fs::read(format!("{DEPS}/{name}")))?;
        let theirs = step(
            &format!("read expected {name}"),
            fs::read(format!("{EXPECTED}/{name}")),
        )?;
        if ours != theirs {
            show_difference(&ours, &theirs);
            return Err(format!(
                "{name}: differs from the host ({} vs {} bytes)",
                ours.len(),
                theirs.len()
            ));
        }
        identical += 1;
    }
    if identical != built {
        return Err(format!("{identical} rlibs compared, {built} built"));
    }
    println!("kernel crates: {identical} rlibs identical to the host");

    let start = Instant::now();
    let (again, fresh) = sbuild(sbuild_quota, rustc_quota)?;
    println!("sbuild again: {again} built, {fresh} fresh");
    println!(
        "measure: sbuild found nothing to do in {} ms",
        start.elapsed().as_millis()
    );
    if again != 0 || fresh != built {
        return Err("second build was not empty".into());
    }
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

/// Écrit, en lignes courtes (le journal de Silex coupe les longues), les
/// premières zones où les deux `.rlib` diffèrent : 32 octets de chaque
/// côté, en hexadécimal.
fn show_difference(ours: &[u8], theirs: &[u8]) {
    let mut at = 0;
    for _ in 0..6 {
        let Some(first) = ours[at.min(ours.len())..]
            .iter()
            .zip(&theirs[at.min(theirs.len())..])
            .position(|(a, b)| a != b)
        else {
            break;
        };
        let start = at + first;
        println!("diff at {start}");
        for (side, bytes) in [("silex", ours), ("host ", theirs)] {
            let end = (start + 32).min(bytes.len());
            let hex: String = bytes[start..end]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            println!("{side} {hex}");
        }
        at = start + 32;
    }
}
