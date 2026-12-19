//! `sbuild-resolve` : le plan que `sbuild` fait seul (`sbuild plan
//! --native`) est celui de `cargo metadata`, pour ce que `sbuild` en lit :
//! espace d'essai, scripts de construction (`vendor/`), Basalte.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

const TARGET: &str = "x86_64-unknown-none";

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        cmd,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn sorted(v: &Value) -> Value {
    let mut a = v.as_array().cloned().unwrap_or_default();
    a.sort_by_key(ToString::to_string);
    Value::Array(a)
}

/// Ce que `sbuild` lit d'un plan, rangé.
fn normalize(plan: &Value) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    for p in plan["packages"].as_array().unwrap() {
        let targets: Vec<Value> = p["targets"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| {
                t["kind"].as_array().unwrap().iter().any(|k| {
                    matches!(
                        k.as_str(),
                        Some("lib" | "rlib" | "proc-macro" | "custom-build" | "bin")
                    )
                })
            })
            .map(|t| {
                json!({"name": t["name"], "kind": t["kind"], "crate_types": t["crate_types"],
                       "edition": t["edition"], "src_path": t["src_path"]})
            })
            .collect();
        let deps: Vec<Value> = p["dependencies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                json!({"name": d["name"], "rename": d["rename"], "kind": d["kind"],
                       "optional": d["optional"], "uses_default_features": d["uses_default_features"],
                       "features": d["features"], "target": d["target"]})
            })
            .collect();
        let mut keep = json!({
            "name": p["name"], "version": p["version"], "source": p["source"],
            "manifest_path": p["manifest_path"], "targets": sorted(&Value::Array(targets)),
            "features": p["features"], "dependencies": sorted(&Value::Array(deps)),
            "links": p["links"],
        });
        for k in [
            "authors",
            "description",
            "homepage",
            "license",
            "license_file",
            "readme",
            "repository",
            "rust_version",
        ] {
            keep[k] = p[k].clone();
        }
        out.insert(p["id"].as_str().unwrap().to_owned(), keep);
    }
    for n in plan["resolve"]["nodes"].as_array().unwrap() {
        let deps: Vec<Value> = n["deps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| json!({"name": d["name"], "pkg": d["pkg"], "dep_kinds": sorted(&d["dep_kinds"])}))
            .collect();
        out.insert(
            format!("node {}", n["id"].as_str().unwrap()),
            sorted(&Value::Array(deps)),
        );
    }
    out.insert("members".into(), sorted(&plan["workspace_members"]));
    out
}

fn compare(ws: &Path) -> usize {
    let cargo: Value = serde_json::from_str(&run(Command::new("cargo")
        .current_dir(ws)
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .args(["--all-features", "--filter-platform", TARGET])))
    .unwrap();
    let ours: Value = serde_json::from_str(&run(Command::new(env!("CARGO_BIN_EXE_sbuild"))
        .current_dir(ws)
        .args(["plan", "--native", "--target", TARGET])))
    .unwrap();
    let (cargo, ours) = (normalize(&cargo), normalize(&ours));
    assert_eq!(
        ours.keys().collect::<Vec<_>>(),
        cargo.keys().collect::<Vec<_>>(),
        "{}: packages",
        ws.display()
    );
    for (k, v) in &cargo {
        assert_eq!(&ours[k], v, "{}: {k}", ws.display());
    }
    cargo.len()
}

#[test]
fn espace_d_essai() {
    compare(&manifest_dir().join("tests/espace"));
}

#[test]
fn scripts_et_vendor() {
    compare(&manifest_dir().join("tests/scripts"));
}

#[test]
fn basalte() {
    let ws = std::env::var_os("SBUILD_BASALTE").map_or_else(
        || manifest_dir().join("../../target/basalte"),
        PathBuf::from,
    );
    compare(&ws);
}

/// Générateur pseudo-aléatoire (xorshift), graine fixe : les essais se
/// rejouent à l'identique.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Un espace de travail tiré au sort : `n` crates, chacune dépendant de
/// crates d'indice plus petit (normale, de construction, de
/// développement, d'une plateforme ou d'une autre, renommée, optionnelle,
/// sans fonctionnalités par défaut, avec fonctionnalités), certaines avec
/// `build.rs`, nom de bibliothèque à part, `links` ; `cfg-if` copié dans
/// `vendor/` pour la moitié des espaces.
fn random_workspace(dir: &Path, seed: u64) {
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let n = 3 + rng.below(6) as usize;
    let vendored = seed.is_multiple_of(2);
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    let members: Vec<String> = (0..n).map(|i| format!("\"c{i}\"")).collect();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[workspace]\nresolver = \"3\"\nmembers = [{}]\n\n[workspace.package]\nversion = \"0.{seed}.1\"\nedition = \"2021\"\nlicense = \"MIT\"\n\n[workspace.dependencies]\nc0 = {{ path = \"c0\", features = [\"f0\"] }}\n",
            members.join(", ")
        ),
    )
    .unwrap();
    if vendored {
        let from = manifest_dir().join("tests/scripts/vendor");
        copy(&from, &dir.join("vendor"));
        std::fs::write(
            dir.join(".cargo/config.toml"),
            "[source.crates-io]\nreplace-with = \"v\"\n\n[source.v]\ndirectory = \"vendor\"\n",
        )
        .unwrap();
    }
    let platforms = [
        "'cfg(target_os = \"none\")'",
        "'cfg(unix)'",
        "'cfg(not(windows))'",
        "\"x86_64-unknown-none\"",
        "'cfg(any(windows, target_arch = \"x86_64\"))'",
    ];
    for i in 0..n {
        let c = dir.join(format!("c{i}"));
        std::fs::create_dir_all(c.join("src")).unwrap();
        std::fs::write(c.join("src/lib.rs"), "#![no_std]\n").unwrap();
        let mut toml = format!(
            "[package]\nname = \"c{i}\"\nversion.workspace = true\nedition.workspace = true\nlicense.workspace = true\ndescription = \"crate {i}\"\n"
        );
        if rng.below(3) == 0 {
            std::fs::write(c.join("build.rs"), "fn main() {}\n").unwrap();
            if rng.below(2) == 0 {
                toml.push_str(&format!("links = \"l{i}\"\n"));
            }
        }
        if rng.below(4) == 0 {
            toml.push_str(&format!("\n[lib]\nname = \"bib{i}\"\n"));
        }
        let mut features = vec![format!("f{i} = []")];
        let mut sections: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut optional = Vec::new();
        for j in 0..i {
            if rng.below(3) != 0 {
                continue;
            }
            let section = match rng.below(6) {
                0 => "build-dependencies".to_owned(),
                1 => "dev-dependencies".to_owned(),
                2 => format!("target.{}.dependencies", platforms[rng.below(5) as usize]),
                _ => "dependencies".to_owned(),
            };
            let normal = section == "dependencies";
            let local = if rng.below(4) == 0 {
                format!("r{j}")
            } else {
                format!("c{j}")
            };
            let mut spec = vec![format!("path = \"../c{j}\"")];
            if local != format!("c{j}") {
                spec.push(format!("package = \"c{j}\""));
            }
            if normal && rng.below(3) == 0 {
                spec.push("optional = true".into());
                optional.push(local.clone());
            }
            if rng.below(3) == 0 {
                spec.push("default-features = false".into());
            }
            if rng.below(2) == 0 {
                spec.push(format!("features = [\"f{j}\"]"));
            }
            let line = if j == 0 && local == "c0" && rng.below(2) == 0 {
                let optional = if optional.contains(&local) {
                    ", optional = true"
                } else {
                    ""
                };
                format!("c0 = {{ workspace = true{optional} }}")
            } else {
                format!("{local} = {{ {} }}", spec.join(", "))
            };
            sections.entry(section).or_default().push(line);
        }
        if vendored && rng.below(2) == 0 {
            sections
                .entry("dependencies".into())
                .or_default()
                .push("cfg-if = \"1.0.0\"".into());
        }
        if let Some(o) = optional.first() {
            features.push(format!("avec = [\"dep:{o}\"]"));
        }
        if rng.below(2) == 0 {
            features.push(format!("default = [\"f{i}\"]"));
        }
        toml.push_str(&format!("\n[features]\n{}\n", features.join("\n")));
        for (section, lines) in sections {
            toml.push_str(&format!("\n[{section}]\n{}\n", lines.join("\n")));
        }
        std::fs::write(c.join("Cargo.toml"), toml).unwrap();
    }
    run(Command::new("cargo")
        .current_dir(dir)
        .args(["generate-lockfile", "--offline"]));
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let dest = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &dest);
        } else {
            std::fs::copy(&path, &dest).unwrap();
        }
    }
}

#[test]
fn graphes_aleatoires() {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("graphes");
    let mut packages = 0;
    for seed in 1..=20 {
        let dir = base.join(format!("g{seed}"));
        random_workspace(&dir, seed);
        packages += compare(&dir);
    }
    println!("20 graphs, {packages} entries, same plan as cargo metadata");
}

/// Sans plan, `sbuild build` fait le sien : mêmes commandes, à l'octet,
/// qu'avec celui de `cargo metadata` (les empreintes de nommage ne
/// dépendent pas de la racine où le plan a été fait).
#[test]
fn construction_sans_plan() {
    for (ws, packages) in [
        ("tests/espace", &["-p", "essai-a"][..]),
        ("tests/scripts", &["-p", "scripts-app"][..]),
    ] {
        let ws = manifest_dir().join(ws);
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sans-plan");
        std::fs::create_dir_all(&dir).unwrap();
        let plan = dir.join("plan.json");
        std::fs::write(
            &plan,
            run(Command::new(env!("CARGO_BIN_EXE_sbuild"))
                .current_dir(&ws)
                .args(["plan", "--target", TARGET])),
        )
        .unwrap();
        let dry = |extra: &[&str]| {
            run(Command::new(env!("CARGO_BIN_EXE_sbuild"))
                .current_dir(&ws)
                .env_remove("RUSTFLAGS")
                .env_remove("CARGO_ENCODED_RUSTFLAGS")
                .args(["build", "--dry-run", "--target", TARGET, "--target-dir"])
                .arg(dir.join("t"))
                .args(packages)
                .args(extra))
        };
        let with_plan = dry(&["--plan", plan.to_str().unwrap()]);
        assert!(!with_plan.is_empty());
        assert_eq!(dry(&[]), with_plan, "{}", ws.display());
    }
}

/// Sources d'un registre introuvables (ni `vendor/`, ni cache, comme sous
/// Silex) : le plan se fait, la construction qui en a besoin est refusée.
#[test]
fn registre_absent() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("registre-absent");
    let _ = std::fs::remove_dir_all(&dir);
    copy(&manifest_dir().join("tests/scripts"), &dir);
    std::fs::remove_dir_all(dir.join("vendor")).unwrap();
    std::fs::remove_file(dir.join(".cargo/config.toml")).unwrap();
    let sbuild = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_sbuild"))
            .current_dir(&dir)
            .env("CARGO_HOME", dir.join("nulle-part"))
            .args(args)
            .output()
            .unwrap()
    };
    let plan = sbuild(&["plan", "--native", "--target", TARGET]);
    assert!(
        plan.status.success(),
        "{}",
        String::from_utf8_lossy(&plan.stderr)
    );
    let out = sbuild(&[
        "build",
        "--dry-run",
        "--target",
        TARGET,
        "-p",
        "scripts-gen",
    ]);
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && text.contains("`cfg-if` is outside the workspace"),
        "{text}"
    );
}
