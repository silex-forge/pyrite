//! `kernel-tests-on-silex` : sous Silex, `sbuild test` construit pour
//! Silex (`x86_64-unknown-silex`) et lance les essais de logique de
//! `basalte-frame-alloc` et `basalte-cap`, dépendances de développement
//! comprises, dans la copie de l'espace de travail de Basalte
//! (`/toolchain/essais/basalte-complet` : ses sources, sans plan), **sans
//! plan fait sur l'hôte** : `sbuild` lit lui-même les `Cargo.toml` et
//! `Cargo.lock` (résolution de `sbuild`, jalon 5.5).
//!
//! Le scénario attend :
//! - `plan: made by sbuild, N packages` (`sbuild plan --native`) ;
//! - `sbuild test: exit 0, N built` ;
//! - `tests: basalte-frame-alloc passed` et `tests: basalte-cap passed`
//!   (les lignes `test result: ok.` des deux exécutables d'essais) ;
//! - `measure: …`.

use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};
use std::time::Instant;

/// L'espace de travail (en lecture seule).
const SRC: &str = "/toolchain/essais/basalte-complet";
/// Le dossier de construction, sur le volume de travail (`pyrite-workd`,
/// 64 Mio : celui d'`ardoised` n'en a que 8).
const TARGET_DIR: &str = "/work/essais-noyau";
const TARGET: &str = "x86_64-unknown-silex";

const SBUILD_QUOTA: u64 = 3400 << 20;
const JOB_QUOTA: u64 = 1100 << 20;

fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

fn sbuild(args: &[&str], memory: u64, job: u64) -> Result<(bool, String), String> {
    let out = step(
        "sbuild",
        Command::new("/toolchain/bin/sbuild")
            .current_dir(SRC)
            .args(args)
            .args(["--target", TARGET, "--rustc", "/toolchain/bin/rustc"])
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

fn run() -> Result<(), String> {
    let quota = |n: usize, default: u64| {
        std::env::args()
            .nth(n)
            .and_then(|q| q.parse().ok())
            .unwrap_or(default)
    };
    let (memory, job) = (quota(1, SBUILD_QUOTA), quota(2, JOB_QUOTA));

    let start = Instant::now();
    let (ok, plan) = sbuild(&["plan", "--native"], memory, job)?;
    if !ok {
        return Err(format!("sbuild plan --native: {plan}"));
    }
    let packages = plan.matches("\"manifest_path\"").count();
    println!("plan: made by sbuild, {packages} packages");
    println!("measure: plan took {} ms", start.elapsed().as_millis());

    let start = Instant::now();
    let (ok, said) = sbuild(
        &[
            "test",
            // `release` : sans les dossiers incrémentaux du profil `dev`
            // (75 Mio sur l'hôte), 13 Mio en tout.
            "--release",
            "-p",
            "basalte-frame-alloc",
            "-p",
            "basalte-cap",
            "-j",
            "2",
            "--target-dir",
            TARGET_DIR,
        ],
        memory,
        job,
    )?;
    let built = said
        .lines()
        .filter(|l| l.trim_start().starts_with("Compiling "))
        .count();
    // Les unités à la fois, toujours : le scénario vérifie que sbuild se
    // compte.
    for line in said.lines().filter(|l| l.trim_start().starts_with("Jobs ")) {
        println!("sbuild: {}", line.trim());
    }
    if !ok {
        for line in said.lines().filter(|l| !l.trim().is_empty()) {
            println!("sbuild: {line}");
        }
        return Err("sbuild test failed".into());
    }
    println!("sbuild test: exit 0, {built} built");
    println!(
        "measure: sbuild test took {} ms",
        start.elapsed().as_millis()
    );
    // Chaque exécutable écrit son bilan après la ligne `Running tests of`.
    let mut current = None;
    let mut passed = Vec::new();
    for line in said.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("Running tests of ") {
            current = rest.split_whitespace().next().map(str::to_owned);
        } else if line.starts_with("test result: ok.") {
            if let Some(p) = current.take() {
                println!(
                    "tests: {p} passed ({})",
                    line.trim_start_matches("test result: ok. ")
                );
                passed.push(p);
            }
        }
    }
    for p in ["basalte-frame-alloc", "basalte-cap"] {
        if !passed.iter().any(|x| x == p) {
            return Err(format!("no passing test result for {p}"));
        }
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
