//! Programme `std` pour Silex qui compile un « bonjour » sous Silex.
//!
//! Lancé par l'exécuteur de Pyrite avec le service de la chaîne monté sous
//! `/toolchain` (`PYRITE_TOOLCHAIN=1`, scripts/scenario-rustc.sh), il
//! écrit sur sa sortie, que le lanceur recopie au journal :
//!
//! - `toolchain: libstd found, read-only` : la `std` de la cible est
//!   lisible sous `/toolchain`, et y écrire est refusé ;
//! - `source: /bonjour.rs written` : le programme à compiler, écrit sur le
//!   volume d'Ardoise ;
//! - `rustc: exit 0` : `/toolchain/bin/rustc`, lancé par
//!   `std::process::Command`, a compilé `/bonjour.rs` et l'a lié par
//!   `/toolchain/bin/wild` (que `rustc` lance à son tour) ;
//! - `measure: rustc ran in <n> ms` (lecture de `rustc` comprise) ;
//! - `executable: /bonjour, ELF position-independent x86-64, <n> bytes` ;
//! - `run: /bonjour said "bonjour", exit 0` : l'exécutable, lu sur le
//!   volume d'Ardoise et lancé par `std::process::Command`, a écrit
//!   `bonjour` ;
//! - `measure: reading rustc took <n> ms (<b> bytes)` et `measure:
//!   reading toolchain took <n> ms (<b> bytes, <k> files)` : ce que coûte
//!   la lecture, par `std::fs`, de `rustc`, de `wild` et de la `std` de la
//!   cible (ce qu'éviteraient des images partagées en lecture seule,
//!   demande amont A1) ;
//!
//! puis `bye` et la fin avec 0. Tout écart finit avec 1, la raison au
//! journal (et la sortie de `rustc`).
//!
//! Arguments : le quota de `rustc` en octets (défaut 384 Mio), puis celui
//! de l'éditeur de liens (défaut 128 Mio), que `rustc` lui donne par
//! `SILEX_CHILD_QUOTA`.

use std::fs;
use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};

/// Le programme compilé.
const SOURCE: &str = "fn main() {\n    println!(\"bonjour\");\n}\n";

/// `rustc`, lu au service de la chaîne.
const RUSTC: &str = "/toolchain/bin/rustc";

/// L'éditeur de liens, lu au service de la chaîne.
const LINKER: &str = "/toolchain/bin/wild";

/// Où `rustc` trouve la `std` de la cible.
const LIBS: &str = "/toolchain/lib/rustlib/x86_64-unknown-silex/lib";

const RUSTC_QUOTA: u64 = 384 << 20;
const LINKER_QUOTA: u64 = 128 << 20;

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

fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

fn run() -> Result<(), String> {
    let quota = |n: usize, default: u64| {
        std::env::args()
            .nth(n)
            .and_then(|q| q.parse().ok())
            .unwrap_or(default)
    };
    let (rustc_quota, linker_quota) = (quota(1, RUSTC_QUOTA), quota(2, LINKER_QUOTA));

    let libstd = step("read_dir toolchain", fs::read_dir(LIBS))?
        .filter_map(Result::ok)
        .any(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("libstd-") && name.ends_with(".rlib")
        });
    if !libstd {
        return Err(format!("no libstd-*.rlib in {LIBS}"));
    }
    match fs::write("/toolchain/written", "x") {
        Ok(()) => return Err("writing under /toolchain was accepted".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("writing under /toolchain: {e}"));
        }
        Err(_) => {}
    }
    println!("toolchain: libstd found, read-only");

    step("write source", fs::write("/bonjour.rs", SOURCE))?;
    println!("source: /bonjour.rs written");

    let start = std::time::Instant::now();
    let output = step(
        "rustc",
        Command::new(RUSTC)
            .args(["--edition", "2024", "-C", &format!("linker={LINKER}")])
            .args(["-o", "/bonjour", "/bonjour.rs"])
            .env("SILEX_CHILD_QUOTA", linker_quota.to_string())
            .quota(rustc_quota)
            .output(),
    )?;
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        println!("rustc: {line}");
    }
    match output.status.code() {
        Some(0) => {
            println!("rustc: exit 0");
            println!("measure: rustc ran in {} ms", start.elapsed().as_millis());
        }
        other => return Err(format!("rustc: {other:?} ({:?})", output.status)),
    }

    let program = step("read executable", fs::read("/bonjour"))?;
    let elf = program.get(..4) == Some(b"\x7fELF");
    let pie = program.get(16..18) == Some(&[3, 0]);
    let x86_64 = program.get(18..20) == Some(&[62, 0]);
    if !(elf && pie && x86_64) {
        return Err(format!("executable: elf {elf}, pie {pie}, x86-64 {x86_64}"));
    }
    println!(
        "executable: /bonjour, ELF position-independent x86-64, {} bytes",
        program.len()
    );

    let ran = step("run /bonjour", Command::new("/bonjour").output())?;
    let said = String::from_utf8_lossy(&ran.stdout);
    for line in String::from_utf8_lossy(&ran.stderr).lines() {
        println!("bonjour: {line}");
    }
    match ran.status.code() {
        Some(0) if said == "bonjour\n" => println!("run: /bonjour said \"bonjour\", exit 0"),
        other => return Err(format!("run: {said:?}, {other:?} ({:?})", ran.status)),
    }

    measure_reading()
}

/// Mesure la lecture de ce que `rustc` et `wild` lisent : `rustc`, `wild`
/// et chaque fichier de la `std` de la cible.
fn measure_reading() -> Result<(), String> {
    let start = std::time::Instant::now();
    let rustc = step("read rustc", fs::read(RUSTC))?.len();
    println!(
        "measure: reading rustc took {} ms ({rustc} bytes)",
        start.elapsed().as_millis()
    );
    let mut bytes = rustc + step("read wild", fs::read(LINKER))?.len();
    let mut files = 2;
    for entry in step("read_dir toolchain", fs::read_dir(LIBS))? {
        let path = step("toolchain entry", entry)?.path();
        bytes += step("read library", fs::read(&path))?.len();
        files += 1;
    }
    println!(
        "measure: reading toolchain took {} ms ({bytes} bytes, {files} files)",
        start.elapsed().as_millis()
    );
    Ok(())
}
