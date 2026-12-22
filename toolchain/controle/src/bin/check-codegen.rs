//! `check-codegen [--permis <fichier>] <elf>…` : refuse le code d'un
//! noyau qui écrit l'état étendu d'un fil (MMX, SSE, AVX, x87, `MXCSR`) ou
//! accède sous `rsp`. Le fichier `--permis` nomme, une par ligne, les
//! fonctions dont l'`asm!` écrit à la main touche l'état étendu (`#`
//! commente) : ce qu'elles contiennent est dit, pas refusé. Sort avec 1 et
//! la liste des instructions refusées, avec 0 sinon.

use std::process::ExitCode;

fn allowed(path: &str) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path} : {e}"))?;
    Ok(text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut permitted = Vec::new();
    if args.first().map(String::as_str) == Some("--permis") && args.len() >= 2 {
        match allowed(&args[1]) {
            Ok(list) => permitted = list,
            Err(e) => {
                eprintln!("check-codegen : {e}");
                return ExitCode::from(2);
            }
        }
        args.drain(..2);
    }
    if args.is_empty() {
        eprintln!("usage : check-codegen [--permis <fichier>] <elf>…");
        return ExitCode::from(2);
    }
    let mut refused = 0;
    for path in &args {
        let report = match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|elf| pyrite_controle::codegen::check_with(&elf, &permitted))
        {
            Ok(report) => report,
            Err(e) => {
                eprintln!("check-codegen : {path} : {e}");
                return ExitCode::from(2);
            }
        };
        for (label, list) in [("permis", &report.allowed), ("refusé", &report.findings)] {
            for f in list {
                println!(
                    "{path}: {label} : {:#x} {}+{:#x} : {:?} : {}",
                    f.address, f.symbol, f.offset, f.kind, f.instruction
                );
            }
        }
        println!(
            "check-codegen : {path} : {} instructions, {} lectures de l'état étendu, {} permises, {} refusées",
            report.instructions,
            report.simd_reads,
            report.allowed.len(),
            report.findings.len()
        );
        refused += report.findings.len();
    }
    if refused == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
