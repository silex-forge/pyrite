//! La sortie d'un script de construction : les lignes `cargo::clé=valeur`
//! (ou `cargo:clé=valeur`, l'ancienne forme) qu'il écrit. Ce qui règle la
//! bibliothèque du paquet est rendu dans l'ordre où cargo l'ajoute à la
//! commande de `rustc` : chemins (`-L`), bibliothèques (`-l`), arguments
//! de l'éditeur de liens (`-C link-arg`, pour ce qui se lie seulement),
//! `--cfg`, `--check-cfg` ; les variables (`rustc-env`) vont à son
//! environnement.

use std::path::PathBuf;

/// Ce qu'un script a demandé.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Output {
    pub link_search: Vec<String>,
    pub link_lib: Vec<String>,
    /// `rustc-link-arg` (tout ce qui se lie) et `rustc-link-arg-bins` (les
    /// exécutables seulement), dans l'ordre du script : (exécutables
    /// seulement, argument).
    pub link_arg: Vec<(bool, String)>,
    pub cfg: Vec<String>,
    pub check_cfg: Vec<String>,
    pub env: Vec<(String, String)>,
    /// Fichiers ou dossiers dont un changement relance le script.
    pub rerun_if_changed: Vec<PathBuf>,
    /// Variables dont un changement relance le script.
    pub rerun_if_env_changed: Vec<String>,
    pub warnings: Vec<String>,
    /// `cargo::metadata=CLÉ=VALEUR` : `DEP_<links>_<CLÉ>` des dépendants.
    pub metadata: Vec<(String, String)>,
}

impl Output {
    /// Lit la sortie standard d'un script.
    ///
    /// # Errors
    ///
    /// Une instruction que `sbuild` ne sait pas suivre (édition de liens
    /// d'un exécutable, `rustc-flags`…) ou mal formée.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut out = Self::default();
        for line in text.lines() {
            let (rest, new_form) = if let Some(r) = line.strip_prefix("cargo::") {
                (r, true)
            } else if let Some(r) = line.strip_prefix("cargo:") {
                (r, false)
            } else {
                continue;
            };
            let Some((key, value)) = rest.split_once('=') else {
                return Err(format!("build script: malformed line `{line}`"));
            };
            let value = value.to_owned();
            match key {
                "rustc-link-search" => out.link_search.push(value),
                "rustc-link-lib" => out.link_lib.push(value),
                "rustc-link-arg" => out.link_arg.push((false, value)),
                "rustc-link-arg-bins" => out.link_arg.push((true, value)),
                "rustc-cfg" => out.cfg.push(value),
                "rustc-check-cfg" => out.check_cfg.push(value),
                "rustc-env" => {
                    let (k, v) = value
                        .split_once('=')
                        .ok_or_else(|| format!("build script: malformed `{line}`"))?;
                    out.env.push((k.to_owned(), v.to_owned()));
                }
                "rerun-if-changed" => out.rerun_if_changed.push(PathBuf::from(value)),
                "rerun-if-env-changed" => out.rerun_if_env_changed.push(value),
                "warning" => out.warnings.push(value),
                "metadata" if new_form => {
                    let (k, v) = value
                        .split_once('=')
                        .ok_or_else(|| format!("build script: malformed `{line}`"))?;
                    out.metadata.push((k.to_owned(), v.to_owned()));
                }
                // L'ancienne forme : toute clé inconnue est une métadonnée.
                other if !new_form && !other.starts_with("rustc-") => {
                    out.metadata.push((other.to_owned(), value));
                }
                other => {
                    return Err(format!(
                        "build script: `cargo::{other}` not supported by sbuild"
                    ));
                }
            }
        }
        Ok(out)
    }

    /// Les arguments ajoutés à la commande d'une unité du paquet :
    /// `linked` pour ce qui se lie (exécutable, essais), `bin` pour un
    /// exécutable.
    #[must_use]
    pub fn rustc_args(&self, linked: bool, bin: bool) -> Vec<String> {
        let mut a = Vec::new();
        for s in &self.link_search {
            a.push("-L".into());
            a.push(s.clone());
        }
        for l in &self.link_lib {
            a.push("-l".into());
            a.push(l.clone());
        }
        for (bins_only, arg) in &self.link_arg {
            if linked && (bin || !bins_only) {
                a.push("-C".into());
                a.push(format!("link-arg={arg}"));
            }
        }
        for c in &self.cfg {
            a.push("--cfg".into());
            a.push(c.clone());
        }
        for c in &self.check_cfg {
            a.push("--check-cfg".into());
            a.push(c.clone());
        }
        a
    }
}

/// Les variables `CARGO_CFG_*` d'un script, d'après `rustc --print cfg` :
/// une par nom, valeurs jointes par des virgules (dans l'ordre de `rustc`).
#[must_use]
pub fn cfg_env(print_cfg: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in print_cfg.lines() {
        let (name, value) = match line.split_once('=') {
            Some((n, v)) => (n, v.trim_matches('"')),
            None => (line, ""),
        };
        if name.is_empty() || name == "debug_assertions" {
            continue;
        }
        let key = format!("CARGO_CFG_{}", name.to_uppercase().replace('-', "_"));
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) if !value.is_empty() => {
                if !v.is_empty() {
                    v.push(',');
                }
                v.push_str(value);
            }
            Some(_) => {}
            None => out.push((key, value.to_owned())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions() {
        let text = "bonjour\ncargo::rustc-cfg=essai\ncargo:rustc-cfg=ancien\n\
                    cargo::rustc-check-cfg=cfg(essai)\ncargo::rustc-env=A=b=c\n\
                    cargo::rustc-link-search=native=/x\ncargo::rustc-link-lib=static=y\n\
                    cargo::rerun-if-changed=build.rs\ncargo::rerun-if-env-changed=CC\n\
                    cargo::warning=attention\ncargo::metadata=root=/r\ncargo:include=/i\n\
                    cargo::rustc-link-arg=-Tl.ld\ncargo::rustc-link-arg-bins=--gc\n";
        let out = Output::parse(text).unwrap();
        assert_eq!(out.cfg, ["essai", "ancien"]);
        assert_eq!(out.env, [("A".to_owned(), "b=c".to_owned())]);
        assert_eq!(out.rerun_if_changed, [PathBuf::from("build.rs")]);
        assert_eq!(out.rerun_if_env_changed, ["CC"]);
        assert_eq!(out.warnings, ["attention"]);
        assert_eq!(
            out.metadata,
            [
                ("root".to_owned(), "/r".to_owned()),
                ("include".to_owned(), "/i".to_owned())
            ]
        );
        // Une bibliothèque ne reçoit pas les arguments de l'édition de liens.
        assert!(!out.rustc_args(false, false).iter().any(|a| a == "-C"));
        assert_eq!(
            out.rustc_args(true, false)
                .iter()
                .filter(|a| a.starts_with("link-arg"))
                .collect::<Vec<_>>(),
            ["link-arg=-Tl.ld"]
        );
        assert_eq!(
            out.rustc_args(true, true),
            [
                "-L",
                "native=/x",
                "-l",
                "static=y",
                "-C",
                "link-arg=-Tl.ld",
                "-C",
                "link-arg=--gc",
                "--cfg",
                "essai",
                "--cfg",
                "ancien",
                "--check-cfg",
                "cfg(essai)"
            ]
        );
        assert_eq!(
            out.rustc_args(false, false),
            [
                "-L",
                "native=/x",
                "-l",
                "static=y",
                "--cfg",
                "essai",
                "--cfg",
                "ancien",
                "--check-cfg",
                "cfg(essai)"
            ]
        );
    }

    #[test]
    fn refus() {
        assert!(Output::parse("cargo::rustc-flags=-l x\n").is_err());
        assert!(Output::parse("cargo::rustc-cfg\n").is_err());
        assert!(Output::parse("cargo::inconnu=1\n").is_err());
    }

    #[test]
    fn configuration() {
        let env = cfg_env(
            "debug_assertions\npanic=\"abort\"\ntarget_arch=\"x86_64\"\n\
             target_feature=\"sse\"\ntarget_feature=\"sse2\"\nub_checks\n",
        );
        assert_eq!(
            env,
            [
                ("CARGO_CFG_PANIC".to_owned(), "abort".to_owned()),
                ("CARGO_CFG_TARGET_ARCH".to_owned(), "x86_64".to_owned()),
                ("CARGO_CFG_TARGET_FEATURE".to_owned(), "sse,sse2".to_owned()),
                ("CARGO_CFG_UB_CHECKS".to_owned(), String::new()),
            ]
        );
    }
}
