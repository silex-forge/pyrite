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
//!   `std::process::Command`, a compilé `/bonjour.rs` en objet ;
//! - `measure: rustc ran in <n> ms` (lecture de `rustc` comprise) ;
//! - `object: /bonjour.o, ELF relocatable x86-64, <n> bytes, main defined` ;
//!
//! puis `bye` et la fin avec 0. Tout écart finit avec 1, la raison au
//! journal (et la sortie de `rustc`).
//!
//! Argument : le quota de `rustc` en octets (défaut 384 Mio).

use std::fs;
use std::os::silex::process::CommandExt;
use std::process::{Command, ExitCode};

/// Le programme compilé.
const SOURCE: &str = "fn main() {\n    println!(\"bonjour\");\n}\n";

/// `rustc`, lu au service de la chaîne.
const RUSTC: &str = "/toolchain/bin/rustc";

/// Où `rustc` trouve la `std` de la cible.
const LIBS: &str = "/toolchain/lib/rustlib/x86_64-unknown-silex/lib";

const RUSTC_QUOTA: u64 = 384 << 20;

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
    let quota = std::env::args()
        .nth(1)
        .and_then(|q| q.parse().ok())
        .unwrap_or(RUSTC_QUOTA);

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
            .args([
                "--edition",
                "2024",
                "--emit",
                "obj",
                "-o",
                "/bonjour.o",
                "/bonjour.rs",
            ])
            .quota(quota)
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

    let object = step("read object", fs::read("/bonjour.o"))?;
    let elf = object.get(..4) == Some(b"\x7fELF");
    let relocatable = object.get(16..18) == Some(&[1, 0]);
    let x86_64 = object.get(18..20) == Some(&[62, 0]);
    let main = object.windows(5).any(|w| w == b"main\0");
    if !(elf && relocatable && x86_64 && main) {
        return Err(format!(
            "object: elf {elf}, relocatable {relocatable}, x86-64 {x86_64}, main {main}"
        ));
    }
    println!(
        "object: /bonjour.o, ELF relocatable x86-64, {} bytes, main defined",
        object.len()
    );
    Ok(())
}
