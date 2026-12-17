//! `silex-as` : `silex-as [-o objet] [--64] [source | -]` ; sans source (ou
//! avec `-`), le texte est lu sur l'entrée standard, comme le donne
//! `rustc_codegen_cranelift` ; sans `-o`, l'objet est `a.out`.

use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("silex-as: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut output = String::from("a.out");
    let mut input: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "-o" => output = args.next().ok_or("`-o` sans fichier")?,
            "--64" | "--noexecstack" => {}
            "-" => input = None,
            _ if a.starts_with('-') => return Err(format!("option `{a}` inconnue")),
            _ => input = Some(a),
        }
    }
    let text = match &input {
        Some(path) => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?,
        None => {
            let mut s = String::new();
            std::io::stdin()
                .read_to_string(&mut s)
                .map_err(|e| format!("entrée standard : {e}"))?;
            s
        }
    };
    let object = silex_as::assemble(&text)?;
    std::fs::write(&output, object).map_err(|e| format!("{output}: {e}"))
}
