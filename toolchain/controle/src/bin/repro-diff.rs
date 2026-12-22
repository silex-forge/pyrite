//! `repro-diff <a> <b>` : les différences entre deux ELF, une par ligne
//! (en-tête, segments, sections, symboles, relocations). Sort avec 0 si
//! les deux fichiers sont identiques à l'octet, avec 1 sinon.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = args.as_slice() else {
        eprintln!("usage : repro-diff <a> <b>");
        return ExitCode::from(2);
    };
    let read = |p: &str| std::fs::read(p).map_err(|e| format!("{p} : {e}"));
    let found = read(a)
        .and_then(|x| read(b).map(|y| (x, y)))
        .and_then(|(x, y)| pyrite_controle::diff::diff(&x, &y));
    match found {
        Ok(list) if list.is_empty() => {
            println!("repro-diff : {a} et {b} identiques");
            ExitCode::SUCCESS
        }
        Ok(list) => {
            for line in &list {
                println!("{line}");
            }
            println!("repro-diff : {} différences", list.len());
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("repro-diff : {e}");
            ExitCode::from(2)
        }
    }
}
