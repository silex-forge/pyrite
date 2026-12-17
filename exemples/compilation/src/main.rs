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
//! - `rustc: exit 0` (deux fois de plus) : une macro procédurale maison
//!   (`#[proc_macro_derive(Bonjour, attributes(salut))]`, édition 2021)
//!   compilée en `/libbonjour_derive.so` (sous Silex, un exécutable que
//!   `rustc` lance pour dérouler ses macros), puis `/derive.rs` (édition
//!   2024) qui la dérive ; `run: /derive said "bonjour de Silex, champ
//!   salut", exit 0` ; `macro panic: reported by rustc, exit 1` : une
//!   macro de la même crate qui panique est rapportée par `rustc`, qui
//!   finit avec 1 sans mourir ;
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

/// Une macro procédurale maison : `#[derive(Bonjour)]` donne à la
/// structure une fonction `bonjour()` qui la nomme, avec ses champs
/// marqués `#[salut]` (attribut d'aide).
const DERIVE_SOURCE: &str = r#"use proc_macro::{TokenStream, TokenTree};

#[proc_macro_derive(Bonjour, attributes(salut))]
pub fn derive_bonjour(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    let mut name = String::new();
    let mut fields = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        if token.to_string() == "struct" {
            name = tokens[i + 1].to_string();
        }
        if let TokenTree::Group(group) = token {
            let inner: Vec<TokenTree> = group.stream().into_iter().collect();
            for (j, t) in inner.iter().enumerate() {
                if t.to_string() == "[salut]" {
                    if let Some(TokenTree::Ident(field)) = inner.get(j + 1) {
                        fields.push(field.to_string());
                    }
                }
            }
        }
    }
    let said = format!("bonjour de {name}, champ {}", fields.join(", "));
    format!("impl {name} {{ fn bonjour() -> &'static str {{ {said:?} }} }}")
        .parse()
        .unwrap()
}

#[proc_macro]
pub fn panique(_input: TokenStream) -> TokenStream {
    panic!("la macro panique")
}
"#;

/// Une crate dont la macro panique : `rustc` doit le dire, pas mourir.
const PANIC_USER: &str = "bonjour_derive::panique!();\nfn main() {}\n";

/// La crate qui dérive `Bonjour`.
const DERIVE_USER: &str = r#"use bonjour_derive::Bonjour;

#[derive(Bonjour)]
#[allow(dead_code)]
struct Silex {
    #[salut]
    salut: u8,
}

fn main() {
    println!("{}", Silex::bonjour());
}
"#;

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

/// Quotas de `rustc` et des programmes qu'il lance (éditeur de liens,
/// macros procédurales).
#[derive(Clone, Copy)]
struct Quotas {
    rustc: u64,
    linker: u64,
}

/// Lance `/toolchain/bin/rustc` avec `args` (et l'éditeur de liens de
/// Silex), recopie ses diagnostics et exige le code 0 (`rustc: exit 0`).
fn rustc(args: &[&str], quotas: Quotas) -> Result<(), String> {
    let output = rustc_output(args, quotas)?;
    for line in String::from_utf8_lossy(&output.stderr).lines() {
        println!("rustc: {line}");
    }
    match output.status.code() {
        Some(0) => {
            println!("rustc: exit 0");
            Ok(())
        }
        other => Err(format!("rustc: {other:?} ({:?})", output.status)),
    }
}

/// Lance `/toolchain/bin/rustc` avec `args` et rend sa sortie.
fn rustc_output(args: &[&str], quotas: Quotas) -> Result<std::process::Output, String> {
    step(
        "rustc",
        Command::new(RUSTC)
            .args(["-C", &format!("linker={LINKER}")])
            .args(args)
            .env("SILEX_CHILD_QUOTA", quotas.linker.to_string())
            .quota(quotas.rustc)
            .output(),
    )
}

/// Exige un exécutable ELF indépendant de la position, x86-64.
fn check_executable(path: &str) -> Result<(), String> {
    let program = step("read executable", fs::read(path))?;
    let elf = program.get(..4) == Some(b"\x7fELF");
    let pie = program.get(16..18) == Some(&[3, 0]);
    let x86_64 = program.get(18..20) == Some(&[62, 0]);
    if !(elf && pie && x86_64) {
        return Err(format!("{path}: elf {elf}, pie {pie}, x86-64 {x86_64}"));
    }
    println!(
        "executable: {path}, ELF position-independent x86-64, {} bytes",
        program.len()
    );
    Ok(())
}

/// Lance `path` et exige qu'il écrive `expected` (une ligne) et finisse
/// avec 0.
fn run_program(path: &str, expected: &str) -> Result<(), String> {
    let ran = step("run", Command::new(path).output())?;
    let said = String::from_utf8_lossy(&ran.stdout);
    for line in String::from_utf8_lossy(&ran.stderr).lines() {
        println!("{path}: {line}");
    }
    match ran.status.code() {
        Some(0) if said.strip_suffix('\n') == Some(expected) => {
            println!("run: {path} said \"{expected}\", exit 0");
            Ok(())
        }
        other => Err(format!(
            "run {path}: {said:?}, {other:?} ({:?})",
            ran.status
        )),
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

    let quotas = Quotas {
        rustc: rustc_quota,
        linker: linker_quota,
    };
    let start = std::time::Instant::now();
    rustc(
        &["--edition", "2024", "-o", "/bonjour", "/bonjour.rs"],
        quotas,
    )?;
    println!("measure: rustc ran in {} ms", start.elapsed().as_millis());
    check_executable("/bonjour")?;
    run_program("/bonjour", "bonjour")?;

    // Une macro procédurale (édition 2021) compilée sous Silex, puis une
    // crate (édition 2024) qui la dérive.
    step(
        "write macro",
        fs::write("/bonjour_derive.rs", DERIVE_SOURCE),
    )?;
    step("write user", fs::write("/derive.rs", DERIVE_USER))?;
    let start = std::time::Instant::now();
    rustc(
        &[
            "--edition",
            "2021",
            "--crate-type",
            "proc-macro",
            "--crate-name",
            "bonjour_derive",
            // Comme Cargo pour une crate `proc-macro`.
            "--extern",
            "proc_macro",
            "-o",
            "/libbonjour_derive.so",
            "/bonjour_derive.rs",
        ],
        quotas,
    )?;
    println!(
        "measure: proc macro compiled in {} ms",
        start.elapsed().as_millis()
    );
    check_executable("/libbonjour_derive.so")?;
    let start = std::time::Instant::now();
    rustc(
        &[
            "--edition",
            "2024",
            "--extern",
            "bonjour_derive=/libbonjour_derive.so",
            "-o",
            "/derive",
            "/derive.rs",
        ],
        quotas,
    )?;
    println!(
        "measure: derive user compiled in {} ms",
        start.elapsed().as_millis()
    );
    run_program("/derive", "bonjour de Silex, champ salut")?;

    step("write panicking user", fs::write("/panique.rs", PANIC_USER))?;
    let output = rustc_output(
        &[
            "--edition",
            "2024",
            "--extern",
            "bonjour_derive=/libbonjour_derive.so",
            "/panique.rs",
        ],
        quotas,
    )?;
    let said = String::from_utf8_lossy(&output.stderr);
    if output.status.code() != Some(1)
        || !said.contains("proc macro panicked")
        || !said.contains("la macro panique")
    {
        for line in said.lines() {
            println!("rustc: {line}");
        }
        return Err(format!("panicking macro: {:?}", output.status));
    }
    println!("macro panic: reported by rustc, exit 1");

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
