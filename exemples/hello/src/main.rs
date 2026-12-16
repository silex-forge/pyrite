//! Premier programme `std` pour Silex : une ligne par `println!`, un `Vec`
//! et une `String` sur le tas, puis une fin propre (code 0).
//!
//! Le scénario attend au journal du noyau, signées du nom du service :
//! `std: hello from std`, puis `std: 1 + 2 + ... + 100 = 5050 (100 values
//! on the heap)`, puis `std: unsupported: fs args env; a thread joined`, puis
//! `std: time: sleep 1 ms, Instant, SystemTime, process::id`, puis
//! `std: bye from stderr` (sur `stderr`, en trois écritures : une seule
//! ligne du journal).
//!
//! Ce que la `std` minimale ne prend pas encore en charge rend une erreur
//! `Unsupported` (ou une liste vide), sans panique : le programme le
//! vérifie et finit avec 1 sinon.

use std::io::ErrorKind;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

fn main() -> ExitCode {
    println!("hello from std");

    let values: Vec<u64> = (1..=100).collect();
    let sum: u64 = values.iter().sum();
    let mut line = String::from("1 + 2 + ... + 100 = ");
    line.push_str(&sum.to_string());
    println!("{line} ({} values on the heap)", values.len());

    // Fichiers : pas de service de fichiers dans ce scénario ; arguments et
    // environnement : pas encore de bloc de démarrage. Un fil, oui
    // (depuis 0.4.0).
    let fs = std::fs::read("/config/hello").map_err(|e| e.kind());
    let thread = std::thread::Builder::new()
        .spawn(|| 2 + 2)
        .map_err(|e| e.kind())
        .map(|handle| handle.join().ok());
    let args = std::env::args_os().count();
    let env = std::env::vars_os().count();
    if fs != Err(ErrorKind::Unsupported) || thread != Ok(Some(4)) || args != 0 || env != 0 {
        eprintln!("unexpected: fs {fs:?} thread {thread:?} args {args} env {env}");
        return ExitCode::FAILURE;
    }
    println!("unsupported: fs args env; a thread joined");

    // Le temps : jamais de panique ; `sleep` ne rend pas la main avant
    // l'heure, `Instant` ne recule pas.
    let start = Instant::now();
    std::thread::sleep(Duration::from_millis(1));
    let slept = start.elapsed();
    let later = Instant::now();
    let _utc = SystemTime::now();
    let _pid = std::process::id();
    if slept < Duration::from_millis(1) || later < start {
        eprintln!("unexpected: slept {slept:?}");
        return ExitCode::FAILURE;
    }
    println!("time: sleep 1 ms, Instant, SystemTime, process::id");

    // Une ligne écrite en plusieurs morceaux (`eprintln!` n'est pas
    // tamponné) reste une ligne du journal.
    eprintln!("bye from {}", "stderr");
    ExitCode::SUCCESS
}
