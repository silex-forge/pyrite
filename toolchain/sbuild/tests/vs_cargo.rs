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
//!
//! Enfin `tests/scripts` (scripts de construction, dépendance de
//! construction aux fonctionnalités propres à l'hôte, `cargo vendor`) :
//! construit pour de bon par cargo puis par `sbuild -v`, mêmes commandes
//! `rustc` (ce que les scripts ajoutent compris), mêmes sorties des
//! scripts ; relance selon `rerun-if-changed` ; verrou ; `quota.memory`.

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

/// Par unité (dossier de sortie et nom de crate : une crate de l'hôte et
/// de la cible, les scripts de chaque paquet), ses arguments normalisés
/// (sans le chemin de `rustc`). Les lignes sans `--crate-name` (scripts
/// lancés) sont laissées.
fn commands(lines: impl Iterator<Item = String>) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for line in lines {
        let args: Vec<String> = words(&line)
            .into_iter()
            .skip(1)
            .filter(|w| w != "--error-format=json" && !w.starts_with("--json="))
            .map(|w| normalize_word(&w))
            .collect();
        let value = |key: &str| {
            args.iter()
                .position(|w| w == key)
                .map(|i| args[i + 1].clone())
        };
        let Some(name) = value("--crate-name") else {
            continue;
        };
        let test = if args.iter().any(|w| w == "--test") {
            " (test)"
        } else {
            ""
        };
        let key = format!("{} {name}{test}", value("--out-dir").unwrap_or_default());
        assert!(map.insert(key.clone(), args).is_none(), "{key} twice");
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
    let found = running(&text);
    // Dossier de construction neuf : cargo doit avoir lancé rustc. Sans
    // commande lue, la comparaison ne prouverait rien.
    assert!(
        !found.is_empty(),
        "cargo build -v in an empty target dir printed no `Running` line:\n{text}"
    );
    found
}

/// Les commandes `rustc` des lignes `Running `…`` (cargo et `sbuild -v`).
fn running(text: &str) -> BTreeMap<String, Vec<String>> {
    commands(text.lines().filter_map(|l| {
        let l = l.trim_start().strip_prefix("Running `")?;
        Some(l.strip_suffix('`').unwrap_or(l).to_owned())
    }))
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

/// Les fichiers d'un dossier, chemin relatif et contenu, dans l'ordre.
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_path_buf();
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    out
}

/// Le dossier `OUT_DIR` du script de `package` (`build/<paquet>-*/out`).
fn out_dir(t: &Path, profile: &str, package: &str) -> PathBuf {
    let build = t.join(TARGET).join(profile).join("build");
    let found: Vec<PathBuf> = fs::read_dir(&build)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{package}-"))
                && p.join("out").is_dir()
        })
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].join("out")
}

#[test]
fn scripts_de_construction() {
    let dir = scratch("scripts");
    let ws = dir.join("espace");
    copy(&manifest_dir().join("tests/scripts"), &ws);
    let plan = dir.join("plan.json");
    make_plan(&ws, &plan);
    let t = dir.join("t");
    for (profile, extra) in [("debug", &[][..]), ("release", &["--release"][..])] {
        let expected = cargo(&ws, &t, extra);
        let cargo_out = tree(&out_dir(&t, profile, "scripts-gen"));
        fs::remove_dir_all(&t).unwrap();
        let mut args = extra.to_vec();
        args.extend(["-v", "-j", "3"]);
        let (ok, text) = sbuild(&ws, &plan, &t, &args);
        assert!(ok, "{text}");
        let got = running(&text);
        assert_eq!(
            got.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>(),
            "{profile}: units"
        );
        for (unit, args) in &expected {
            assert_eq!(&got[unit], args, "{profile}: {unit}");
        }
        assert_eq!(expected.len(), 7, "{expected:#?}");
        let ours = tree(&out_dir(&t, profile, "scripts-gen"));
        assert_eq!(ours, cargo_out, "{profile}: OUT_DIR");
        let carres = String::from_utf8(ours[Path::new("carres.rs")].clone()).unwrap();
        // `hote` pour l'outil du script seulement : 0, 1, 4… et pas 1, 2, 5….
        assert!(carres.contains("&[0, 1, 4, 9, 16, 25, ]"), "{carres}");
        println!("scripts {profile}: {} units, same as cargo", expected.len());
    }

    // Rien à refaire ; puis la donnée nommée par rerun-if-changed.
    let build = || {
        let (ok, text) = sbuild(&ws, &plan, &t, &["--release"]);
        assert!(ok, "{text}");
        text
    };
    let text = build();
    assert!(summary(&text).0.is_empty(), "{text}");
    fs::write(ws.join("gen/data/limite.txt"), "30\n").unwrap();
    let text = build();
    assert!(summary(&text).0.is_empty(), "same content: {text}");
    fs::write(ws.join("gen/data/limite.txt"), "10\n").unwrap();
    let text = build();
    let (built, _) = summary(&text);
    assert_eq!(built, ["scripts-app", "scripts-gen"], "{text}");
    assert!(
        text.contains("Running scripts-gen (build script)"),
        "{text}"
    );
    let carres =
        fs::read_to_string(out_dir(&t, "release", "scripts-gen").join("carres.rs")).unwrap();
    assert!(carres.contains("&[0, 1, 4, 9, ]"), "{carres}");

    // Un seul sbuild par dossier de construction.
    fs::write(t.join(".sbuild-lock"), "1\n").unwrap();
    let (ok, text) = sbuild(&ws, &plan, &t, &["--release"]);
    assert!(!ok && text.contains("locked by another sbuild"), "{text}");
    fs::remove_file(t.join(".sbuild-lock")).unwrap();

    // La mémoire : -j ramené à ce qui tient, refus si rien ne tient.
    let mib = |n: u64| (n << 20).to_string();
    let (ok, text) = sbuild(
        &ws,
        &plan,
        &t,
        &["-j", "8", "--memory", &mib(1400), "--job-memory", &mib(600)],
    );
    assert!(ok && text.contains("Jobs 2 (of 8;"), "{text}");
    let (ok, text) = sbuild(
        &ws,
        &plan,
        &t,
        &["--memory", &mib(600), "--job-memory", &mib(600)],
    );
    assert!(!ok && text.contains("quota.memory: "), "{text}");

    // sbuild se compte : un quota qui porterait deux unités sans lui n'en
    // porte qu'une avec son tas, et la construction passe avec une seule
    // unité à la fois, le journal le dit.
    let (ok, text) = sbuild(
        &ws,
        &plan,
        &t,
        &[
            "-j",
            "8",
            "--memory",
            &mib(64 + 2 * 600),
            "--job-memory",
            &mib(600),
        ],
    );
    assert!(ok && text.contains("Jobs 2 (of 8;"), "{text}");
    assert!(text.contains("Jobs reduced to 1 (sbuild uses "), "{text}");
    assert!(!text.contains("no quota left"), "{text}");
}

/// Le triplet de l'hôte.
fn host() -> String {
    let out = Command::new("rustc").arg("-vV").output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap()
        .to_owned()
}

/// `sbuild test` : pour l'hôte, mêmes commandes `rustc` que `cargo test
/// --no-run -v` (bibliothèques, essais `--test` avec les dépendances de
/// développement et leurs fonctionnalités), puis les essais lancés.
#[test]
fn essais_comme_cargo() {
    let dir = scratch("essais");
    let ws = dir.join("espace");
    copy(&manifest_dir().join("tests/espace"), &ws);
    let host = host();
    let plan = dir.join("plan.json");
    let out = Command::new(env!("CARGO_BIN_EXE_sbuild"))
        .current_dir(&ws)
        .args(["plan", "--target", &host])
        .output()
        .unwrap();
    assert!(out.status.success());
    fs::write(&plan, out.stdout).unwrap();
    let t = dir.join("t");
    let cargo_out = clean_cargo()
        .current_dir(&ws)
        .args([
            "test",
            "--no-run",
            "-v",
            "--color",
            "never",
            "--offline",
            "--locked",
        ])
        .args(["--target", &host, "--target-dir"])
        .arg(&t)
        .args(["-p", "essai-a", "-p", "essai-c"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&cargo_out.stderr).into_owned();
    assert!(cargo_out.status.success(), "{text}");
    let expected = running(&text);
    fs::remove_dir_all(&t).unwrap();
    let ours = Command::new(env!("CARGO_BIN_EXE_sbuild"))
        .current_dir(&ws)
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args(["test", "-v", "--target", &host, "--plan"])
        .arg(&plan)
        .arg("--target-dir")
        .arg(&t)
        .args(["-p", "essai-a", "-p", "essai-c", "--", "--quiet"])
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&ours.stdout).into_owned() + &String::from_utf8_lossy(&ours.stderr);
    assert!(ours.status.success(), "{text}");
    let got = running(&text);
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "units"
    );
    for (unit, args) in &expected {
        assert_eq!(&got[unit], args, "{unit}");
    }
    assert!(
        text.contains("Finished 2 test executables, all passed"),
        "{text}"
    );
}

/// Le noyau de Basalte, un exécutable avec script de construction (`-T
/// linker.ld` par `rustc-link-arg`) : `sbuild build -v` lance les mêmes
/// commandes que `cargo build -v` (bibliothèques, script, exécutable), aux
/// empreintes de nommage près, et le noyau qu'il pose sous son nom a les
/// segments que le script d'édition de liens place, aux mêmes adresses que
/// celui de cargo. (Pas identique à l'octet : les empreintes entrent dans
/// les noms des symboles, et l'ordre du code en dépend.)
#[test]
fn noyau_de_basalte() {
    let ws = basalte();
    assert!(
        ws.join("kernel").is_dir(),
        "{}: no Basalte copy",
        ws.display()
    );
    let dir = scratch("noyau");
    let plan = dir.join("plan.json");
    make_plan(&ws, &plan);
    let t = dir.join("t");
    let args = ["-p", "basalte-kernel", "--release"];
    let expected = cargo(&ws, &t, &args);
    let elf = t.join(TARGET).join("release/basalte-kernel");
    let cargo_elf = fs::read(&elf).unwrap();
    fs::remove_dir_all(&t).unwrap();
    let mut ours = args.to_vec();
    ours.push("-v");
    let (ok, text) = sbuild(&ws, &plan, &t, &ours);
    assert!(ok, "sbuild failed:\n{text}");
    let got = running(&text);
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "units"
    );
    for (unit, a) in &expected {
        assert_eq!(&got[unit], a, "{unit}");
    }
    assert!(
        expected
            .values()
            .any(|a| a.iter().any(|w| w.starts_with("link-arg=-T"))),
        "no linker script in cargo's commands"
    );
    let ours = fs::read(&elf).unwrap();
    assert!(!load_addresses(&ours).is_empty());
    assert_eq!(
        load_addresses(&ours),
        load_addresses(&cargo_elf),
        "segments"
    );
    println!(
        "noyau : {} unités, mêmes commandes que cargo, segments aux mêmes adresses",
        expected.len()
    );
}

/// Point d'entrée, puis adresse virtuelle et droits de chaque segment
/// `PT_LOAD` d'un ELF64.
fn load_addresses(elf: &[u8]) -> Vec<(u64, u32)> {
    let u16_at = |at: usize| u16::from_le_bytes(elf[at..at + 2].try_into().unwrap());
    let u32_at = |at: usize| u32::from_le_bytes(elf[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(elf[at..at + 8].try_into().unwrap());
    let (phoff, phentsize, phnum) = (u64_at(32) as usize, u16_at(54) as usize, u16_at(56));
    let mut out = vec![(u64_at(24), 0)];
    for i in 0..usize::from(phnum) {
        let h = phoff + i * phentsize;
        if u32_at(h) == 1 {
            out.push((u64_at(h + 16), u32_at(h + 4)));
        }
    }
    out
}
