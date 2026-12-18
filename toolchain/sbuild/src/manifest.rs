//! Ce que le plan ne dit pas et que les `Cargo.toml` disent : les lints
//! (`[lints]`, `[workspace.lints]`), les profils (`[profile.*]` de la
//! racine) et les options de `rustc` de `.cargo/config.toml`
//! (`[target.<cible>].rustflags`, sinon `[build].rustflags`).

use std::path::Path;

use toml::{Table, Value};

/// Lit un fichier TOML.
///
/// # Errors
///
/// Fichier illisible ou mal formé.
pub fn read(path: &Path) -> Result<Table, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.parse::<Table>()
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Les options de lints d'un paquet pour `rustc`, dans l'ordre de cargo :
/// par priorité, puis par nom décroissant (sans l'outil).
///
/// # Errors
///
/// Niveau inconnu.
pub fn lint_flags(package: &Table, root: &Table) -> Result<Vec<String>, String> {
    let lints = match package.get("lints") {
        Some(Value::Table(t)) if t.get("workspace").and_then(Value::as_bool) == Some(true) => root
            .get("workspace")
            .and_then(|w| w.get("lints"))
            .and_then(Value::as_table)
            .cloned()
            .unwrap_or_default(),
        Some(Value::Table(t)) => t.clone(),
        _ => Table::new(),
    };
    let mut flags = Vec::new();
    for (tool, table) in &lints {
        if tool == "cargo" {
            continue;
        }
        let Some(table) = table.as_table() else {
            continue;
        };
        for (name, config) in table {
            let (level, priority) = match config {
                Value::String(level) => (level.as_str(), 0),
                Value::Table(t) => (
                    t.get("level").and_then(Value::as_str).unwrap_or(""),
                    t.get("priority").and_then(Value::as_integer).unwrap_or(0),
                ),
                _ => return Err(format!("lint `{name}`: bad configuration")),
            };
            if !matches!(level, "allow" | "warn" | "deny" | "forbid") {
                return Err(format!("lint `{name}`: unknown level `{level}`"));
            }
            let option = if tool == "rust" {
                format!("--{level}={name}")
            } else {
                format!("--{level}={tool}::{name}")
            };
            flags.push((priority, std::cmp::Reverse(name.clone()), option));
        }
    }
    flags.sort();
    Ok(flags.into_iter().map(|(_, _, o)| o).collect())
}

/// Un profil résolu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// `dev` ou `release` : nom du dossier (`debug` ou `release`).
    pub dir: &'static str,
    pub opt_level: String,
    /// `None`, sinon `1`, `2`, `line-tables-only`…
    pub debuginfo: Option<String>,
    pub debug_assertions: bool,
    pub overflow_checks: bool,
    pub panic_abort: bool,
    pub codegen_units: Option<i64>,
    pub incremental: bool,
    /// `None`, `debuginfo` ou `symbols`.
    pub strip: Option<String>,
}

fn debuginfo(v: &Value) -> Result<Option<String>, String> {
    Ok(match v {
        Value::Boolean(false) | Value::Integer(0) => None,
        Value::Boolean(true) | Value::Integer(2) => Some("2".into()),
        Value::Integer(1) => Some("1".into()),
        Value::String(s) => match s.as_str() {
            "none" => None,
            "full" => Some("2".into()),
            "limited" => Some("1".into()),
            "line-tables-only" | "line-directives-only" => Some(s.clone()),
            _ => return Err(format!("profile: bad debug `{s}`")),
        },
        _ => return Err("profile: bad debug".into()),
    })
}

/// Le profil `release` (sinon `dev`) de la racine `root`.
///
/// # Errors
///
/// Réglage non pris en charge (`lto`, profils hérités, réglages par
/// paquet) ou mal formé.
pub fn profile(root: &Table, release: bool) -> Result<Profile, String> {
    let name = if release { "release" } else { "dev" };
    let mut p = if release {
        Profile {
            dir: "release",
            opt_level: "3".into(),
            debuginfo: None,
            debug_assertions: false,
            overflow_checks: false,
            panic_abort: false,
            codegen_units: None,
            incremental: false,
            strip: None,
        }
    } else {
        Profile {
            dir: "debug",
            opt_level: "0".into(),
            debuginfo: Some("2".into()),
            debug_assertions: true,
            overflow_checks: true,
            panic_abort: false,
            codegen_units: None,
            incremental: true,
            strip: None,
        }
    };
    let table = root
        .get("profile")
        .and_then(|t| t.get(name))
        .and_then(Value::as_table)
        .cloned()
        .unwrap_or_default();
    let mut strip_set = false;
    for (key, v) in &table {
        let bad = || format!("profile.{name}.{key}: bad value");
        match key.as_str() {
            "opt-level" => {
                p.opt_level = match v {
                    Value::Integer(n) => n.to_string(),
                    Value::String(s) => s.clone(),
                    _ => return Err(bad()),
                }
            }
            "debug" => p.debuginfo = debuginfo(v)?,
            "debug-assertions" => p.debug_assertions = v.as_bool().ok_or_else(bad)?,
            "overflow-checks" => p.overflow_checks = v.as_bool().ok_or_else(bad)?,
            "panic" => p.panic_abort = v.as_str().ok_or_else(bad)? == "abort",
            "codegen-units" => p.codegen_units = Some(v.as_integer().ok_or_else(bad)?),
            "incremental" => p.incremental = v.as_bool().ok_or_else(bad)?,
            "strip" => {
                strip_set = true;
                p.strip = match v {
                    Value::Boolean(true) => Some("symbols".into()),
                    Value::Boolean(false) => None,
                    Value::String(s) if s == "none" => None,
                    Value::String(s) if s == "debuginfo" || s == "symbols" => Some(s.clone()),
                    _ => return Err(bad()),
                }
            }
            "lto" if matches!(v, Value::Boolean(false)) || v.as_str() == Some("off") => {}
            _ => return Err(format!("profile.{name}.{key}: not supported by sbuild")),
        }
    }
    // Comme cargo : sans informations de débogage demandées, elles sont
    // retirées de ce que la bibliothèque standard apporte.
    if !strip_set && p.debuginfo.is_none() {
        p.strip = Some("debuginfo".into());
    }
    Ok(p)
}

/// L'éditeur de liens de la cible `triple`, comme cargo :
/// `CARGO_TARGET_<TRIPLE>_LINKER`, sinon `target.<triple>.linker` de
/// `.cargo/config.toml` ; `None` : celui de `rustc`.
///
/// # Errors
///
/// Fichier mal formé.
pub fn linker_from(
    root: &Path,
    triple: &str,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Option<String>, String> {
    let var = format!(
        "CARGO_TARGET_{}_LINKER",
        triple.to_uppercase().replace(['-', '.'], "_")
    );
    if let Some(linker) = env(&var) {
        return Ok(Some(linker));
    }
    let path = root.join(".cargo/config.toml");
    if !path.exists() {
        return Ok(None);
    }
    match read(&path)?
        .get("target")
        .and_then(|t| t.get(triple))
        .and_then(|t| t.get("linker"))
    {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("target.{triple}.linker: bad value")),
    }
}

/// Les options de `rustc` ajoutées à chaque unité, comme cargo : celles de
/// `CARGO_ENCODED_RUSTFLAGS` (séparées par 0x1f), sinon de `RUSTFLAGS`
/// (séparées par des blancs), sinon de `.cargo/config.toml`. `env` lit
/// une variable d'environnement.
///
/// # Errors
///
/// Fichier mal formé.
pub fn rustflags_from(
    root: &Path,
    target: &str,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Vec<String>, String> {
    if let Some(encoded) = env("CARGO_ENCODED_RUSTFLAGS") {
        return Ok(encoded
            .split('\x1f')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect());
    }
    if let Some(flags) = env("RUSTFLAGS") {
        return Ok(flags.split_whitespace().map(str::to_owned).collect());
    }
    rustflags(root, target)
}

/// Les options de `rustc` de `.cargo/config.toml` à la racine `root` pour
/// la cible `target`.
///
/// # Errors
///
/// Fichier mal formé.
pub fn rustflags(root: &Path, target: &str) -> Result<Vec<String>, String> {
    let path = root.join(".cargo/config.toml");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let config = read(&path)?;
    let flags = config
        .get("target")
        .and_then(|t| t.get(target))
        .and_then(|t| t.get("rustflags"))
        .or_else(|| config.get("build").and_then(|b| b.get("rustflags")));
    match flags {
        None => Ok(Vec::new()),
        Some(Value::String(s)) => Ok(s.split_whitespace().map(str::to_owned).collect()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| "rustflags: not a string".to_owned())
            })
            .collect(),
        Some(_) => Err("rustflags: bad value".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Table {
        s.parse().unwrap()
    }

    #[test]
    fn lints_ordre_de_cargo() {
        let root = t(r#"
            [workspace.lints.rust]
            missing_docs = "warn"
            unused = { level = "deny", priority = -1 }
            [workspace.lints.clippy]
            pedantic = { level = "warn", priority = -1 }
            module_name_repetitions = "allow"
        "#);
        let flags = lint_flags(&t("[lints]\nworkspace = true"), &root).unwrap();
        assert_eq!(
            flags,
            [
                "--deny=unused",
                "--warn=clippy::pedantic",
                "--allow=clippy::module_name_repetitions",
                "--warn=missing_docs"
            ]
        );
        let own = lint_flags(&t("[lints.rust]\nunsafe_code = \"forbid\""), &root).unwrap();
        assert_eq!(own, ["--forbid=unsafe_code"]);
        assert!(lint_flags(&t(""), &root).unwrap().is_empty());
        assert!(lint_flags(&t("[lints.rust]\nx = \"loud\""), &root).is_err());
    }

    #[test]
    fn rustflags_de_l_environnement() {
        let nowhere = Path::new("/nulle/part");
        let env = |vars: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                vars.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| (*v).to_owned())
            }
        };
        assert!(rustflags_from(nowhere, "t", env(&[])).unwrap().is_empty());
        assert_eq!(
            rustflags_from(nowhere, "t", env(&[("RUSTFLAGS", " -C  a=b --cfg x ")])).unwrap(),
            ["-C", "a=b", "--cfg", "x"]
        );
        assert_eq!(
            rustflags_from(
                nowhere,
                "t",
                env(&[
                    ("RUSTFLAGS", "-C x"),
                    ("CARGO_ENCODED_RUSTFLAGS", "--cfg\x1fa b")
                ])
            )
            .unwrap(),
            ["--cfg", "a b"]
        );
    }

    #[test]
    fn editeur_de_liens() {
        let nowhere = Path::new("/nulle/part");
        let none = |_: &str| None;
        assert_eq!(linker_from(nowhere, "x86_64-unknown-silex", none), Ok(None));
        let env = |k: &str| {
            (k == "CARGO_TARGET_X86_64_UNKNOWN_SILEX_LINKER")
                .then(|| "/toolchain/bin/wild".to_owned())
        };
        assert_eq!(
            linker_from(nowhere, "x86_64-unknown-silex", env),
            Ok(Some("/toolchain/bin/wild".into()))
        );
    }

    #[test]
    fn profils() {
        let root = t(r#"
            [profile.dev]
            opt-level = 1
            panic = "abort"
            [profile.release]
            debug = 1
            strip = "symbols"
        "#);
        let dev = profile(&root, false).unwrap();
        assert_eq!(
            (dev.opt_level.as_str(), dev.panic_abort, dev.incremental),
            ("1", true, true)
        );
        let rel = profile(&root, true).unwrap();
        assert_eq!(rel.debuginfo.as_deref(), Some("1"));
        assert_eq!(rel.strip.as_deref(), Some("symbols"));
        assert_eq!(
            profile(&t(""), true).unwrap().strip.as_deref(),
            Some("debuginfo")
        );
        assert!(profile(&t("[profile.dev]\nlto = true"), false).is_err());
    }
}
