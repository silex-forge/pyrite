//! `cadres <elf> [n] [fonction…]` : les `n` plus grands cadres de pile
//! (20 par défaut), ou ceux des fonctions nommées (noms démêlés sans
//! empreinte ; tous leurs exemplaires).

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage : cadres <elf> [n] [fonction…]");
        return ExitCode::from(2);
    };
    let (count, names) = match args.get(1).map(|a| a.parse::<usize>()) {
        Some(Ok(n)) => (n, &args[2..]),
        _ => (20, &args[1..]),
    };
    let found = match std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(|elf| pyrite_controle::frames::frames(&elf))
    {
        Ok(found) => found,
        Err(e) => {
            eprintln!("cadres : {path} : {e}");
            return ExitCode::from(2);
        }
    };
    let total: u64 = found.iter().map(|f| f.bytes).sum();
    let chosen: Vec<_> = if names.is_empty() {
        found.iter().take(count).collect()
    } else {
        found.iter().filter(|f| names.contains(&f.symbol)).collect()
    };
    for f in chosen {
        println!("{:>8} {:#x} {}", f.bytes, f.address, f.symbol);
    }
    println!(
        "cadres : {path} : {} fonctions avec un cadre, {total} octets en tout",
        found.len()
    );
    ExitCode::SUCCESS
}
