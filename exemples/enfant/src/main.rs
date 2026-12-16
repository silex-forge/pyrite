//! Programme `std` pour Silex lancé par `std-process` (jamais par `init`) :
//! ce qu'il fait dépend de son premier argument.
//!
//! - `echo <mots…>` : écrit sur `stdout` ses arguments, la variable
//!   `PYRITE`, son dossier courant, la première ligne d'`Ardoise.txt` lue
//!   par un chemin relatif (`relative ok …` si le parent lui a transmis le
//!   service de fichiers, `relative error …` sinon),
//!   puis ce qu'il lit sur `stdin` ; écrit `to stderr` sur `stderr` ;
//!   finit avec 7.
//! - `cat` : recopie `stdin` sur `stdout` jusqu'à la fin, finit avec 0.
//! - `quick` : écrit `quick` et finit avec 0.
//! - `fault` : écrit à une adresse jamais projetée (faute de page).
//! - `overflow` : récursion sans fin sur le fil principal (débordement).
//! - `silent` : écrit une ligne sur `stdout`, fermé par le parent.
//! - `inherit` : écrit `inherited line, own log: <oui ou non>` sur
//!   `stdout`, hérité du parent (journal transmis, ou relais du parent).
//! - `wait` : attend sur `stdin`, que le parent ne ferme pas.

#![feature(silex_ext)]

use std::hint::black_box;
use std::io::{Read, Write};

fn deeper(depth: u64) -> u64 {
    let frame = black_box([depth; 64]);
    if black_box(true) {
        deeper(depth + 1).wrapping_add(frame[(depth % 64) as usize])
    } else {
        0
    }
}

fn echo(words: &[String]) -> i32 {
    let mut out = std::io::stdout().lock();
    let cwd = std::env::current_dir().map(|d| d.display().to_string());
    let _ = writeln!(out, "args {}", words.join(" "));
    let _ = writeln!(
        out,
        "env PYRITE={}",
        std::env::var("PYRITE").unwrap_or_default()
    );
    let _ = writeln!(out, "cwd {}", cwd.unwrap_or_else(|e| format!("{e:?}")));
    let first = std::fs::read_to_string("Ardoise.txt")
        .map(|t| t.lines().next().unwrap_or_default().to_string());
    let _ = match first {
        Ok(line) => writeln!(out, "relative ok {line}"),
        Err(e) => writeln!(out, "relative error {:?}", e.kind()),
    };
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let _ = write!(out, "stdin {input}");
    let _ = out.flush();
    eprintln!("to stderr");
    7
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let code = match args.get(1).map(String::as_str) {
        Some("echo") => echo(&args[2..]),
        Some("cat") => {
            let copied = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::stdout().lock());
            i32::from(copied.is_err())
        }
        Some("quick") => {
            println!("quick");
            0
        }
        Some("fault") => {
            // Une adresse jamais projetée dans un processus de Silex.
            let p = black_box(0x10usize) as *mut u64;
            unsafe { p.write_volatile(1) };
            println!("survived the fault");
            1
        }
        Some("overflow") => {
            println!("child survived the overflow: {}", deeper(0));
            1
        }
        Some("inherit") => {
            let own = std::os::silex::env::named_handle("log").is_some();
            println!(
                "inherited line, own log: {}",
                if own { "yes" } else { "no" }
            );
            0
        }
        Some("silent") => {
            println!("this line must not be seen");
            0
        }
        Some("wait") => {
            let mut byte = [0u8; 1];
            let _ = std::io::stdin().read(&mut byte);
            0
        }
        _ => {
            eprintln!("enfant: unknown mode {args:?}");
            2
        }
    };
    std::process::exit(code);
}
