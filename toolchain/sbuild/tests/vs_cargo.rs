//! `sbuild-vs-cargo` : pour un même espace de travail, `sbuild build
//! --dry-run` écrit les mêmes commandes `rustc` que `cargo build -v`, aux
//! empreintes de nommage près (`-C metadata`, `-C extra-filename`, propres
//! à chacun) et sans `--error-format=json`, que `sbuild` ne demande pas.
//!
//! Deux espaces : `tests/espace` (fonctionnalités par défaut, optionnelles
//! et faibles, renommage, dépendance de développement non unifiée, nom de
//! bibliothèque à part, lints, profils, `rustflags`) et Basalte (copie
//! épinglée sous `target/basalte`, ou `SBUILD_BASALTE`) : toutes ses
//! bibliothèques de `lib/`, profils `dev` et `release`.
//!
//! Puis une vraie construction de `tests/espace` : tout est construit,
//! rien la seconde fois, rien après une réécriture à l'identique, la
//! chaîne des dépendants après un changement de contenu.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET: &str = "x86_64-unknown-none";

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn basalte() -> PathBuf {
    std::env::var_os("SBUILD_BASALTE").map_or_else(
        || manifest_dir().join("../../target/basalte"),
        PathBuf::from,
    )
}

/// Découpe une ligne de commande écrite par cargo (guillemets simples).
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                any = true;
            }
            ' ' if !quoted => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

/// Retire les empreintes de nommage (16 chiffres hexadécimaux).
fn normalize_word(w: &str) -> String {
    let bytes = w.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i..i + 16)
            .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
            && i > 0
            && matches!(bytes[i - 1], b'-' | b'=')
            && !bytes.get(i + 16).is_some_and(u8::is_ascii_hexdigit);
        if hex {
            out.push('#');
            i += 16;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

/// Par nom de crate, ses arguments normalisés (sans le chemin de `rustc`).
fn commands(lines: impl Iterator<Item = String>) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for line in lines {
        let args: Vec<String> = words(&line)
            .into_iter()
            .skip(1)
            .filter(|w| w != "--error-format=json" && !w.starts_with("--json="))
            .map(|w| normalize_word(&w))
            .collect();
        let name = args
            .iter()
            .position(|w| w == "--crate-name")
            .map(|i| args[i + 1].clone())
            .expect("--crate-name");
        assert!(map.insert(name.clone(), args).is_none(), "{name} twice");
    }
    map
}

/// `cargo` sans ce que l'environnement des essais lui ferait changer
/// (profils, `rustflags`, sortie : la CI demande la couleur, qui glisse des
/// séquences d'échappement devant `Running`) : `sbuild` ne lit que les
/// fichiers.
fn clean_cargo() -> Command {
    let mut cmd = Command::new("cargo");
    for (key, _) in std::env::vars_os() {
        let key = key.to_string_lossy();
        if [
            "CARGO_PROFILE_",
            "CARGO_BUILD_",
            "CARGO_TERM_",
            "CARGO_TARGET_",
            "CARGO_ENCODED_RUSTFLAGS",
            "RUSTFLAGS",
            "RUSTC_WRAPPER",
        ]
        .iter()
        .any(|p| key.starts_with(p))
        {
            cmd.env_remove(&*key);
        }
    }
    cmd
}

fn cargo(ws: &Path, target_dir: &Path, extra: &[&str]) -> BTreeMap<String, Vec<String>> {
    let _ = fs::remove_dir_all(target_dir);
    let out = clean_cargo()
        .current_dir(ws)
        .args([
            "build",
            "-v",
            "--color",
            "never",
            "--offline",
            "--locked",
            "--target",
            TARGET,
            "--target-dir",
        ])
        .arg(target_dir)
        .args(extra)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "cargo build failed:\n{text}");
    let found = commands(text.lines().filter_map(|l| {
        let l = l.trim_start().strip_prefix("Running `")?;
        Some(l.strip_suffix('`').unwrap_or(l).to_owned())
    }));
    // Dossier de construction neuf : cargo doit avoir lancé rustc. Sans
    // commande lue, la comparaison ne prouverait rien.
    assert!(
        !found.is_empty(),
        "cargo build -v in an empty target dir printed no `Running` line:\n{text}"
    );
    found
}

fn make_plan(ws: &Path, file: &Path) {
    let out = Command::new(env!("CARGO_BIN_EXE_sbuild"))
        .current_dir(ws)
        .env_remove("CARGO_TARGET_DIR")
        .args(["plan", "--target", TARGET])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    fs::write(file, out.stdout).unwrap();
}

fn sbuild(ws: &Path, plan: &Path, target_dir: &Path, extra: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sbuild"))
        .current_dir(ws)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args(["build", "--target", TARGET, "--plan"])
        .arg(plan)
        .arg("--target-dir")
        .arg(target_dir)
        .args(extra)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

fn compare(ws: &Path, name: &str, extra: &[&str]) -> usize {
    let dir = scratch(name);
    let plan = dir.join("plan.json");
    make_plan(ws, &plan);
    let target_dir = dir.join("t");
    let expected = cargo(ws, &target_dir, extra);
    let mut dry = extra.to_vec();
    dry.push("--dry-run");
    let (ok, text) = sbuild(ws, &plan, &target_dir, &dry);
    assert!(ok, "sbuild failed:\n{text}");
    let got = commands(text.lines().map(str::to_owned));
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "{name}: units"
    );
    for (crate_name, args) in &expected {
        assert_eq!(&got[crate_name], args, "{name}: {crate_name}");
    }
    println!(
        "{name}: {} units, same rustc commands as cargo",
        expected.len()
    );
    expected.len()
}

#[test]
fn espace_d_essai() {
    let ws = manifest_dir().join("tests/espace");
    assert_eq!(
        compare(&ws, "espace-plus", &["-p", "essai-a", "--features", "plus"]),
        3
    );
    assert_eq!(
        compare(
            &ws,
            "espace-sans-defaut",
            &["-p", "essai-a", "--no-default-features"]
        ),
        2
    );
    assert_eq!(
        compare(&ws, "espace-release", &["-p", "essai-c", "--release"]),
        2
    );
    assert_eq!(
        compare(&ws, "espace-deux", &["-p", "essai-b", "-p", "essai-c"]),
        2
    );
}

#[test]
fn bibliotheques_de_basalte() {
    let ws = basalte();
    assert!(
        ws.join("lib").is_dir(),
        "{}: no Basalte copy (scripts/basalte.sh, or SBUILD_BASALTE)",
        ws.display()
    );
    let mut libs: Vec<String> = Vec::new();
    for entry in fs::read_dir(ws.join("lib")).unwrap() {
        let dir = entry.unwrap().path();
        // Les bibliothèques du noyau (`no_std`) ; celles des outils de
        // l'hôte ne se construisent pas pour la cible.
        let lib = fs::read_to_string(dir.join("src/lib.rs")).unwrap_or_default();
        if !lib.contains("no_std") {
            continue;
        }
        let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
        let name = manifest
            .lines()
            .find_map(|l| l.strip_prefix("name = \""))
            .and_then(|l| l.strip_suffix('"'))
            .unwrap()
            .to_owned();
        libs.push(name);
    }
    libs.sort();
    assert!(libs.len() >= 20, "{libs:?}");
    let mut args: Vec<&str> = Vec::new();
    for l in &libs {
        args.extend(["-p", l]);
    }
    assert_eq!(compare(&ws, "basalte-dev", &args), libs.len());
    args.push("--release");
    assert_eq!(compare(&ws, "basalte-release", &args), libs.len());
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

fn summary(text: &str) -> (Vec<&str>, Vec<&str>) {
    let pick = |prefix: &str| {
        let mut v: Vec<&str> = text
            .lines()
            .filter_map(|l| l.trim_start().strip_prefix(prefix))
            .collect();
        v.sort_unstable();
        v
    };
    (pick("Compiling "), pick("Fresh "))
}

#[test]
fn construction_selon_le_contenu() {
    let dir = scratch("construction");
    let ws = dir.join("espace");
    copy(&manifest_dir().join("tests/espace"), &ws);
    let plan = dir.join("plan.json");
    make_plan(&ws, &plan);
    let t = dir.join("t");
    let build = || {
        let (ok, text) = sbuild(&ws, &plan, &t, &["-p", "essai-a"]);
        assert!(ok, "{text}");
        text
    };
    let all = ["essai-a", "essai-b", "essai-c"];
    assert_eq!(summary(&build()), (all.to_vec(), vec![]));
    assert!(
        t.join(TARGET)
            .join("debug/deps")
            .read_dir()
            .unwrap()
            .any(|e| {
                let name = e.unwrap().file_name();
                let name = name.to_string_lossy();
                name.starts_with("libessai_a-") && name.ends_with(".rlib")
            })
    );
    assert_eq!(summary(&build()), (vec![], all.to_vec()));
    // Même contenu réécrit : la date change, rien n'est refait.
    let lib_c = ws.join("c/src/racine.rs");
    let text = fs::read_to_string(&lib_c).unwrap();
    fs::write(&lib_c, &text).unwrap();
    assert_eq!(summary(&build()), (vec![], all.to_vec()));
    // Contenu changé : c et ce qui en dépend.
    fs::write(&lib_c, text.replace("+ 1", "+ 2")).unwrap();
    assert_eq!(
        summary(&build()),
        (vec!["essai-a", "essai-c"], vec!["essai-b"])
    );
    // Une erreur de compilation : rien n'est marqué, l'unité reste à faire.
    fs::write(&lib_c, "pub fn c() -> u32 { erreur }").unwrap();
    let (ok, text) = sbuild(&ws, &plan, &t, &["-p", "essai-a"]);
    assert!(
        !ok && text.contains("could not compile `essai-c`"),
        "{text}"
    );
    fs::write(&lib_c, text_fixed()).unwrap();
    assert_eq!(
        summary(&build()),
        (vec!["essai-a", "essai-c"], vec!["essai-b"])
    );
}

fn text_fixed() -> &'static str {
    "//! C.\n#![no_std]\n\n/// Deux.\npub fn c() -> u32 {\n    essai_b::b() + 3\n}\n"
}

#[test]
fn refus() {
    let dir = scratch("refus");
    let ws = manifest_dir().join("tests/espace");
    let plan = dir.join("plan.json");
    make_plan(&ws, &plan);
    let t = dir.join("t");
    for (args, message) in [
        (&["-p", "essai-z"][..], "no package `essai-z`"),
        (
            &["-p", "essai-a", "--features", "nulle"][..],
            "no feature `nulle`",
        ),
        (&["--bizarre"][..], "unknown option"),
    ] {
        let (ok, text) = sbuild(&ws, &plan, &t, args);
        assert!(!ok && text.contains(message), "{args:?}: {text}");
    }
    let (ok, text) = sbuild(&ws, &dir.join("absent.json"), &t, &[]);
    assert!(!ok && text.contains("sbuild plan"), "{text}");
}
