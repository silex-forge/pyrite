//! Programme `std` pour Silex qui lit et écrit les fichiers du service
//! d'Ardoise (`ardoised`, volume en mémoire, sous-arbre `home`), liste un
//! dossier et mesure un `sleep` de 10 ms.
//!
//! Le scénario `std-fs` attend au journal du noyau, signées `std:` :
//! - `read /Bienvenue.txt: first line: Bienvenue dans Silex.` ;
//! - `list /: Bienvenue.txt Documents/ Images/` ;
//! - `metadata /Documents/Ardoise.txt: file, modified known` ;
//! - `seek and read: range` ;
//! - `refused: escape not found, absent not found, not a directory, exists` ;
//! - `write: 1000 bytes in, appended, read back` ;
//! - `rename, copy, remove: done` ;
//! - `dirs: create_dir_all, remove_dir_all, listed back` ;
//! - `sync_all: volume validated` ;
//! - `canonicalize: /Bienvenue.txt` ;
//! - `args and env: empty` ;
//! - `sleep 10 ms: at least 10 ms, under 1 s` (et la durée mesurée) ;
//!
//! puis `std: bye` sur `stderr` et la fin avec 0. Tout écart finit avec 1,
//! la raison au journal.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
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

    refused(
        "escape",
        fs::read("/../home/Bienvenue.txt"),
        ErrorKind::NotFound,
    )?;
    refused(
        "escape create",
        File::create("/../system/x"),
        ErrorKind::NotFound,
    )?;
    refused("absent", fs::read("/absent.txt"), ErrorKind::NotFound)?;
    refused(
        "read_dir file",
        fs::read_dir("/Bienvenue.txt"),
        ErrorKind::NotADirectory,
    )?;
    refused(
        "create_new existing",
        File::create_new("/Bienvenue.txt"),
        ErrorKind::AlreadyExists,
    )?;
    println!("refused: escape not found, absent not found, not a directory, exists");

    write_steps()?;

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

/// Écrire : créer, écrire sur plusieurs messages, ajouter, relire ;
/// renommer, copier, supprimer ; dossiers ; valider.
fn write_steps() -> Result<(), String> {
    let data: Vec<u8> = (0..1000u32).map(|i| b'a' + (i % 26) as u8).collect();
    let mut out = step("create", File::create("/Documents/sortie.txt"))?;
    step("write_all", out.write_all(&data))?;
    drop(out);
    let mut more = step(
        "append",
        fs::OpenOptions::new()
            .append(true)
            .open("/Documents/sortie.txt"),
    )?;
    step("append write", more.write_all(b"FIN"))?;
    drop(more);
    let back = step("read back", fs::read("/Documents/sortie.txt"))?;
    if back.len() != 1003 || back[..1000] != data[..] || &back[1000..] != b"FIN" {
        return Err(format!("read back: {} bytes", back.len()));
    }
    println!("write: 1000 bytes in, appended, read back");

    step(
        "rename",
        fs::rename("/Documents/sortie.txt", "/Images/sortie.txt"),
    )?;
    refused(
        "renamed away",
        fs::metadata("/Documents/sortie.txt"),
        ErrorKind::NotFound,
    )?;
    let copied = step("copy", fs::copy("/Images/sortie.txt", "/copie.txt"))?;
    if copied != 1003 || step("copy len", fs::metadata("/copie.txt"))?.len() != 1003 {
        return Err(format!("copy: {copied}"));
    }
    step("remove_file", fs::remove_file("/copie.txt"))?;
    step("remove_file 2", fs::remove_file("/Images/sortie.txt"))?;
    refused("removed", fs::metadata("/copie.txt"), ErrorKind::NotFound)?;
    println!("rename, copy, remove: done");

    step("create_dir_all", fs::create_dir_all("/Travail/a/b"))?;
    step("write in dir", fs::write("/Travail/a/b/note.txt", "note"))?;
    let note = step("read in dir", fs::read_to_string("/Travail/a/b/note.txt"))?;
    refused(
        "remove_dir not empty",
        fs::remove_dir("/Travail/a/b"),
        ErrorKind::DirectoryNotEmpty,
    )?;
    step("remove_dir_all", fs::remove_dir_all("/Travail"))?;
    let mut names = Vec::new();
    for entry in step("read_dir after", fs::read_dir("/"))? {
        names.push(
            step("entry", entry)?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    if note != "note" || names != ["Bienvenue.txt", "Documents", "Images"] {
        return Err(format!("dirs: {note:?} {names:?}"));
    }
    println!("dirs: create_dir_all, remove_dir_all, listed back");

    let file = step("create for sync", File::create("/Documents/valide.txt"))?;
    step("sync_all", file.sync_all())?;
    println!("sync_all: volume validated");
    Ok(())
}
