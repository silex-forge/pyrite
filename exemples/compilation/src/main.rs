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
//!   `rustc` lance pour dérouler ses macros, sans rien de `rustc` : ni
//!   fichiers, ni journal, ni espace de noms), puis `/derive.rs` (édition
//!   2024) qui la dérive et emploie deux autres macros de la crate ;
//!   `run: /derive said "bonjour de Silex, champ salut"`, puis `run:
//!   /derive said "fichiers: source Unsupported, absent Unsupported,
//!   chaine Unsupported"` (la macro n'a lu aucun fichier, pas même la
//!   source que `rustc` compile) et `run: /derive said "bavarde: 0
//!   octets lus"` (une macro qui écrit 300 lignes sur sa sortie standard
//!   et lit son entrée : le pont n'en souffre pas) ; `macro panic: reported
//!   by rustc, exit 1` et `macro loop: killed at the deadline, reported by
//!   rustc` : une crate dont une macro panique et une autre boucle sans
//!   fin (échéance de 30 s, `SILEX_PROC_MACRO_DEADLINE`), rapportées par
//!   `rustc`, qui finit avec 1 sans mourir ;
//! - `rustc: exit 0` : `/asm.rs`, une crate avec `asm!` (opérandes
//!   `in`, `inout`, étiquettes numérotées, `lock`) et `global_asm!`
//!   (sections, `.p2align`, données, opérandes `const` et `sym`),
//!   assemblés par `/toolchain/bin/silex-as` (que `rustc` lance) ; `run:
//!   /asm said "asm: 16 10 14 21 42 0x78563412"` ;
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

/// Ce que la macro voit des fichiers : rien, pas même la source que
/// `rustc` compile.
#[proc_macro]
pub fn fichiers(_input: TokenStream) -> TokenStream {
    let essai = |chemin: &str| match std::fs::read(chemin) {
        Ok(_) => "lu".to_string(),
        Err(e) => format!("{:?}", e.kind()),
    };
    let dit = format!(
        "fichiers: source {}, absent {}, chaine {}",
        essai("/derive.rs"),
        essai("/absent"),
        essai("/toolchain/bin/rustc")
    );
    format!("{dit:?}").parse().unwrap()
}

/// Une macro qui écrit sur sa sortie standard et lit son entrée.
#[proc_macro]
pub fn bavarde(_input: TokenStream) -> TokenStream {
    for i in 0..300 {
        println!("la macro bavarde, ligne {i}");
    }
    let mut lu = String::new();
    let n = std::io::stdin().read_line(&mut lu).unwrap_or(0);
    format!("\"bavarde: {n} octets lus\"").parse().unwrap()
}

/// Une macro qui ne finit pas.
#[proc_macro]
pub fn boucle(_input: TokenStream) -> TokenStream {
    let mut n: u64 = 0;
    loop {
        n = std::hint::black_box(n.wrapping_add(1));
    }
}
"#;

/// Une crate dont une macro panique et une autre boucle : `rustc` doit le
/// dire, pas mourir.
const PANIC_USER: &str = "bonjour_derive::panique!();\nbonjour_derive::boucle!();\nfn main() {}\n";

/// L'échéance des macros pour la crate qui boucle, en secondes.
const LOOP_DEADLINE: &str = "30";

/// Une crate avec `asm!` et `global_asm!`, assemblés par `silex-as`.
const ASM_SOURCE: &str = r#"use std::arch::{asm, global_asm};

global_asm!(
    ".pushsection .text.silex_somme,\"ax\",@progbits",
    ".globl silex_somme",
    ".p2align 4",
    "silex_somme:",
    "    lea rax, [rdi + rsi*2]",
    "    ret",
    ".popsection",
    ".pushsection .rodata.silex_table,\"a\",@progbits",
    ".p2align 3",
    ".globl silex_table",
    "silex_table:",
    "    .quad {fois} * 3",
    ".popsection",
    fois = const 7,
);

#[unsafe(no_mangle)]
extern "C" fn silex_double(x: u64) -> u64 {
    x * 2
}

global_asm!(
    ".pushsection .text.silex_appel,\"ax\",@progbits",
    ".globl silex_appel",
    "silex_appel:",
    "    jmp {f}",
    ".popsection",
    f = sym silex_double,
);

unsafe extern "C" {
    fn silex_somme(a: u64, b: u64) -> u64;
    fn silex_appel(x: u64) -> u64;
    static silex_table: u64;
}

fn main() {
    let mut x: u64 = 5;
    unsafe { asm!("add {0}, {1}", "shl {0}, 1", inout(reg) x, in(reg) 3u64) };
    let mut count: u64 = 0;
    unsafe { asm!("2:", "inc {c}", "cmp {c}, 10", "jb 2b", c = inout(reg) count) };
    let mut cell: u64 = 0;
    let mut add: u64 = 7;
    unsafe { asm!("lock xadd qword ptr [{p}], {v}", p = in(reg) &mut cell, v = inout(reg) add) };
    let mut swapped: u32 = 0x1234_5678;
    unsafe { asm!("bswap {0:e}", inout(reg) swapped) };
    let s = unsafe { silex_somme(4, 5) };
    let t = unsafe { silex_table };
    let d = unsafe { silex_appel(21) };
    assert_eq!((add, cell), (0, 7));
    println!("asm: {x} {count} {s} {t} {d} {swapped:#x}");
}
"#;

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
    println!("{}", bonjour_derive::fichiers!());
    println!("{}", bonjour_derive::bavarde!());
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
    rustc_output_env(args, quotas, &[])
}

/// Lance `/toolchain/bin/rustc` avec `args` et les variables `env`, et
/// rend sa sortie.
fn rustc_output_env(
    args: &[&str],
    quotas: Quotas,
    env: &[(&str, &str)],
) -> Result<std::process::Output, String> {
    step(
        "rustc",
        Command::new(RUSTC)
            .args(["-C", &format!("linker={LINKER}")])
            .args(args)
            .env("SILEX_CHILD_QUOTA", quotas.linker.to_string())
            .envs(env.iter().copied())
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

/// Lance `path` et exige qu'il écrive les lignes `expected` et finisse
/// avec 0.
fn run_program(path: &str, expected: &[&str]) -> Result<(), String> {
    let ran = step("run", Command::new(path).output())?;
    let said = String::from_utf8_lossy(&ran.stdout);
    for line in String::from_utf8_lossy(&ran.stderr).lines() {
        println!("{path}: {line}");
    }
    match ran.status.code() {
        Some(0) if said.lines().eq(expected.iter().copied()) => {
            for line in expected {
                println!("run: {path} said \"{line}\"");
            }
            println!("run: {path} exit 0");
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
    run_program("/bonjour", &["bonjour"])?;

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
    run_program(
        "/derive",
        &[
            "bonjour de Silex, champ salut",
            "fichiers: source Unsupported, absent Unsupported, chaine Unsupported",
            "bavarde: 0 octets lus",
        ],
    )?;

    step("write panicking user", fs::write("/panique.rs", PANIC_USER))?;
    let start = std::time::Instant::now();
    let output = rustc_output_env(
        &[
            "--edition",
            "2024",
            "--extern",
            "bonjour_derive=/libbonjour_derive.so",
            "/panique.rs",
        ],
        quotas,
        &[("SILEX_PROC_MACRO_DEADLINE", LOOP_DEADLINE)],
    )?;
    let said = String::from_utf8_lossy(&output.stderr);
    let killed = format!("did not finish within {LOOP_DEADLINE} s: killed");
    if output.status.code() != Some(1)
        || !said.contains("proc macro panicked")
        || !said.contains("la macro panique")
        || !said.contains(&killed)
    {
        for line in said.lines() {
            println!("rustc: {line}");
        }
        return Err(format!("panicking and looping macros: {:?}", output.status));
    }
    println!("macro panic: reported by rustc, exit 1");
    println!("macro loop: killed at the deadline, reported by rustc");
    println!(
        "measure: panicking and looping macros took {} ms",
        start.elapsed().as_millis()
    );

    // `asm!` et `global_asm!` : `rustc` lance `silex-as`.
    step("write asm", fs::write("/asm.rs", ASM_SOURCE))?;
    let start = std::time::Instant::now();
    rustc(&["--edition", "2024", "-o", "/asm", "/asm.rs"], quotas)?;
    println!(
        "measure: asm crate compiled in {} ms",
        start.elapsed().as_millis()
    );
    run_program("/asm", &["asm: 16 10 14 21 42 0x78563412"])?;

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
