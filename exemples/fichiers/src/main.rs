//! Programme `std` pour Silex qui lit les fichiers du service d'Ardoise
//! (`ardoised`, volume en mémoire, sous-arbre `home`), liste un dossier et
//! mesure un `sleep` de 10 ms.
//!
//! Le scénario `std-fs` attend au journal du noyau, signées `std:` :
//! - `read /Bienvenue.txt: first line: Bienvenue dans Silex.` ;
//! - `list /: Bienvenue.txt Documents/ Images/` ;
//! - `metadata /Documents/Ardoise.txt: file, modified known` ;
//! - `seek and read: range` ;
//! - `refused: write unsupported, escape not found, absent not found, not a directory` ;
//! - `canonicalize: /Bienvenue.txt` ;
//! - `args and env: empty` ;
//! - `sleep 10 ms: at least 10 ms, under 1 s` (et la durée mesurée) ;
//!
//! puis `std: bye` sur `stderr` et la fin avec 0. Tout écart finit avec 1,
//! la raison au journal.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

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

/// L'erreur d'une étape, avec son nom.
fn step<T>(what: &str, result: std::io::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("{what}: {e} ({:?})", e.kind()))
}

/// L'étape doit échouer avec `kind`.
fn refused<T>(what: &str, result: std::io::Result<T>, kind: ErrorKind) -> Result<(), String> {
    match result {
        Err(e) if e.kind() == kind => Ok(()),
        Err(e) => Err(format!("{what}: {:?} instead of {kind:?}", e.kind())),
        Ok(_) => Err(format!("{what}: accepted instead of {kind:?}")),
    }
}

fn run() -> Result<(), String> {
    let text = step("read_to_string", fs::read_to_string("/Bienvenue.txt"))?;
    let first = text.lines().next().unwrap_or("");
    println!("read /Bienvenue.txt: first line: {first}");

    let mut names = Vec::new();
    for entry in step("read_dir", fs::read_dir("/"))? {
        let entry = step("read_dir entry", entry)?;
        let dir = step("file_type", entry.file_type())?.is_dir();
        let name = entry.file_name().to_string_lossy().into_owned();
        names.push(if dir { format!("{name}/") } else { name });
    }
    println!("list /: {}", names.join(" "));

    let meta = step("metadata", fs::metadata("/Documents/Ardoise.txt"))?;
    if !meta.is_file() || meta.len() == 0 || meta.modified().is_err() {
        return Err(format!("metadata: {meta:?}"));
    }
    println!("metadata /Documents/Ardoise.txt: file, modified known");

    let mut file = step("open", File::open("/Documents/Ardoise.txt"))?;
    step("seek", file.seek(SeekFrom::Start(8)))?;
    let mut word = [0u8; 5];
    step("read_exact", file.read_exact(&mut word))?;
    println!("seek and read: {}", String::from_utf8_lossy(&word));

    refused("create", File::create("/neuf.txt"), ErrorKind::Unsupported)?;
    refused(
        "escape",
        fs::read("/../home/Bienvenue.txt"),
        ErrorKind::NotFound,
    )?;
    refused("absent", fs::read("/absent.txt"), ErrorKind::NotFound)?;
    refused(
        "read_dir file",
        fs::read_dir("/Bienvenue.txt"),
        ErrorKind::NotADirectory,
    )?;
    println!("refused: write unsupported, escape not found, absent not found, not a directory");

    let canonical = step(
        "canonicalize",
        fs::canonicalize("Documents/../Bienvenue.txt"),
    )?;
    if canonical != Path::new("/Bienvenue.txt") {
        return Err(format!("canonicalize: {canonical:?}"));
    }
    println!("canonicalize: {}", canonical.display());

    let args = std::env::args_os().count();
    let vars = std::env::vars_os().count();
    if args != 0 || vars != 0 {
        return Err(format!("args {args} vars {vars}"));
    }
    println!("args and env: empty");

    let start = Instant::now();
    std::thread::sleep(Duration::from_millis(10));
    let slept = start.elapsed();
    if slept < Duration::from_millis(10) || slept >= Duration::from_secs(1) {
        return Err(format!("sleep 10 ms lasted {slept:?}"));
    }
    println!("sleep 10 ms: at least 10 ms, under 1 s");
    println!("sleep 10 ms: measured {} us", slept.as_micros());
    Ok(())
}
