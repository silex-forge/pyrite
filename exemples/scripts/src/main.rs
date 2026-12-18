//! `sbuild-build` : sous Silex, `sbuild` construit pour
//! `x86_64-unknown-none` l'espace d'essai des scripts de construction
//! (`toolchain/sbuild/tests/scripts` : trois crates, deux `build.rs`, une
//! dépendance de construction aux fonctionnalités propres à l'hôte,
//! `cfg-if` copié par `cargo vendor`), en `release`, par
//! `/toolchain/bin/rustc` ; les scripts sont compilés pour Silex, liés par
//! `/toolchain/bin/wild` et lancés dans leur bac à sable.
//!
//! Le scénario attend :
//! - `jobs: 3 of 4` : `-j 4` ramené à ce que la mémoire donnée à `sbuild`
//!   permet ;
//! - `sbuild: exit 0, 7 built, 2 scripts run` ;
//! - `sandbox: toolchain hidden, source read-only, OUT_DIR writable` : ce
//!   que le script de `scripts-app` a vu ;
//! - `generated: carres.rs as on the host` ;
//! - `scripts crates: 4 rlibs identical to the host` : les `.rlib` de la
//!   cible, identiques à l'octet à celles que le `rustc` de l'hôte avec
//!   Cranelift a faites (`/toolchain/essais/attendu-scripts`, mis là par
//!   `scripts/toolchain-image.sh`), sources et dossier de construction
//!   renommés de la même façon des deux côtés ;
//! - `sbuild again: 0 built` ;
//! - `quota.memory: refused, nothing built` : une unité ne tient pas
//!   dans la mémoire donnée, `sbuild` refuse sans rien lancer ;
//! - `measure: …`.

use std::fs;
use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};
use std::time::Instant;

/// L'espace de travail (en lecture seule).
const SRC: &str = "/toolchain/essais/scripts";
/// Les `.rlib` faites sur l'hôte.
const EXPECTED: &str = "/toolchain/essais/attendu-scripts";
/// Le dossier de construction (volume inscriptible).
const TARGET_DIR: &str = "/construction";
const RELEASE: &str = "/construction/x86_64-unknown-none/release";

const SBUILD_QUOTA: u64 = 2400 << 20;
const JOB_QUOTA: u64 = 700 << 20;

/// Ce que le script de `gen` écrit avec la limite 30 de l'espace.
const SQUARES: &str = "&[0, 1, 4, 9, 16, 25, ]";

fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

/// Ce qu'une passe de `sbuild` a dit.
struct Said {
    ok: bool,
    text: String,
}

impl Said {
    fn count(&self, prefix: &str) -> usize {
        self.text
            .lines()
            .filter(|l| l.trim_start().starts_with(prefix))
            .count()
    }

    fn line(&self, needle: &str) -> Option<&str> {
        self.text.lines().find(|l| l.contains(needle))
    }

    fn dump(&self) {
        for line in self.text.lines() {
            println!("sbuild: {line}");
        }
    }
}

/// Lance `sbuild build`, `memory` octets donnés à `sbuild`, `job` à
/// chaque `rustc` ou script.
fn sbuild(memory: u64, job: u64) -> Result<Said, String> {
    let rustflags = format!(
        "-Zcodegen-backend=cranelift --remap-path-prefix={SRC}=/scripts-src \
         --remap-path-prefix={TARGET_DIR}=/cible"
    );
    let out = step(
        "sbuild",
        Command::new("/toolchain/bin/sbuild")
            .current_dir(SRC)
            .args(["build", "--target", "x86_64-unknown-none", "--release"])
            .args(["--plan", "sbuild-plan.json", "--target-dir", TARGET_DIR])
            .args(["--rustc", "/toolchain/bin/rustc", "-j", "4"])
            .args(["--memory", &memory.to_string()])
            .args(["--job-memory", &job.to_string()])
            .env("RUSTFLAGS", rustflags)
            .env("RUSTC_BOOTSTRAP", "1")
            .env(
                "CARGO_TARGET_X86_64_UNKNOWN_SILEX_LINKER",
                "/toolchain/bin/wild",
            )
            .quota(memory)
            .output(),
    )?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    Ok(Said {
        ok: out.status.success(),
        text,
    })
}

/// Le `OUT_DIR` du script de `scripts-gen`.
fn gen_out_dir() -> Result<String, String> {
    let build = format!("{RELEASE}/build");
    for entry in step("read_dir build", fs::read_dir(&build))? {
        let name = step("entry", entry)?.file_name();
        let name = name.to_string_lossy().into_owned();
        let out = format!("{build}/{name}/out");
        if name.starts_with("scripts-gen-") && fs::metadata(&out).is_ok() {
            return Ok(out);
        }
    }
    Err(format!("{build}: no OUT_DIR for scripts-gen"))
}

/// Ce que le script de `scripts-app` a vu, d'après son avertissement.
fn check_sandbox(said: &Said) -> Result<(), String> {
    let line = said
        .line("sandbox: toolchain ")
        .ok_or("no sandbox report from the build script of scripts-app")?;
    let seen = |what: &str| {
        line.split(", ")
            .find_map(|part| part.split_once(what).map(|(_, v)| v.trim().to_owned()))
            .unwrap_or_default()
    };
    let (toolchain, source, intrusion, own) = (
        seen("toolchain "),
        seen("source "),
        seen("source write "),
        seen("OUT_DIR write "),
    );
    println!("script saw: toolchain {toolchain}, source {source}");
    println!("script saw: source write {intrusion}, OUT_DIR write {own}");
    if toolchain == "visible" || source != "readable" || intrusion == "written" || own != "written"
    {
        return Err(format!("sandbox not as expected: {line}"));
    }
    println!("sandbox: toolchain hidden, source read-only, OUT_DIR writable");
    Ok(())
}

fn compare_rlibs() -> Result<usize, String> {
    let deps = format!("{RELEASE}/deps");
    let mut identical = 0;
    for entry in step("read_dir deps", fs::read_dir(&deps))? {
        let name = step("entry", entry)?.file_name();
        let name = name.to_string_lossy().into_owned();
        if !name.ends_with(".rlib") {
            continue;
        }
        let ours = step("read rlib", fs::read(format!("{deps}/{name}")))?;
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
    Ok(identical)
}

fn run() -> Result<(), String> {
    let quota = |n: usize, default: u64| {
        std::env::args()
            .nth(n)
            .and_then(|q| q.parse().ok())
            .unwrap_or(default)
    };
    let (memory, job) = (quota(1, SBUILD_QUOTA), quota(2, JOB_QUOTA));

    // Refusée d'abord : rien n'est lancé, le dossier reste vide.
    let start = Instant::now();
    let refused = sbuild(job, job)?;
    if refused.ok || refused.line("quota.memory: ").is_none() {
        refused.dump();
        return Err("a job larger than the memory was not refused".into());
    }
    if fs::metadata(RELEASE).is_ok() {
        return Err(format!("{RELEASE} exists after a refusal"));
    }
    println!("quota.memory: refused, nothing built");
    println!("measure: refusal took {} ms", start.elapsed().as_millis());

    let start = Instant::now();
    let said = sbuild(memory, job)?;
    if !said.ok {
        said.dump();
        return Err("sbuild failed".into());
    }
    let jobs = said
        .line("Jobs ")
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("?")
        .to_owned();
    println!("jobs: {jobs} of 4");
    let (built, scripts) = (said.count("Compiling "), said.count("Running "));
    println!("sbuild: exit 0, {built} built, {scripts} scripts run");
    println!(
        "measure: sbuild built {built} units in {} ms",
        start.elapsed().as_millis()
    );
    if built != 7 || scripts != 2 {
        said.dump();
        return Err(format!("first build: {built} built, {scripts} scripts"));
    }
    check_sandbox(&said)?;

    let generated = step(
        "read carres.rs",
        fs::read_to_string(format!("{}/carres.rs", gen_out_dir()?)),
    )?;
    if !generated.contains(SQUARES) {
        return Err(format!("carres.rs: {generated}"));
    }
    println!("generated: carres.rs as on the host");

    let identical = compare_rlibs()?;
    if identical != 4 {
        return Err(format!("{identical} rlibs compared, 4 expected"));
    }
    println!("scripts crates: {identical} rlibs identical to the host");

    let start = Instant::now();
    let again = sbuild(memory, job)?;
    if !again.ok {
        again.dump();
        return Err("second sbuild failed".into());
    }
    let (rebuilt, rerun) = (again.count("Compiling "), again.count("Running "));
    println!("sbuild again: {rebuilt} built, {rerun} scripts run");
    println!(
        "measure: sbuild found nothing to do in {} ms",
        start.elapsed().as_millis()
    );
    if rebuilt != 0 || rerun != 0 {
        again.dump();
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
