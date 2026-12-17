//! Le graphe des unités : une bibliothèque par paquet activé, ses
//! dépendances, et la ligne de commande de `rustc` qui la construit,
//! argument pour argument celle de `cargo build -v` (aux empreintes de
//! nommage près, et sans `--error-format=json`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use onyx_crypto::digest::Sha256Stream;

use crate::features::Activation;
use crate::manifest::{self, Profile};
use crate::plan::Plan;

/// Une unité de construction : la bibliothèque d'un paquet.
#[derive(Debug, Clone)]
pub struct Unit {
    pub package: String,
    pub crate_name: String,
    /// Empreinte de nommage (`-C metadata`, `-C extra-filename`).
    pub hash: String,
    /// Unités dont elle dépend (indices), avec leur nom d'`--extern`.
    pub deps: Vec<(usize, String)>,
    /// Arguments de `rustc`, lancé depuis la racine de l'espace de travail.
    pub args: Vec<String>,
}

impl Unit {
    /// La bibliothèque produite.
    #[must_use]
    pub fn rlib(&self, deps_dir: &Path) -> PathBuf {
        deps_dir.join(format!("lib{}-{}.rlib", self.crate_name, self.hash))
    }

    /// Les métadonnées produites, que les dépendants lisent.
    #[must_use]
    pub fn rmeta(&self, deps_dir: &Path) -> PathBuf {
        deps_dir.join(format!("lib{}-{}.rmeta", self.crate_name, self.hash))
    }

    /// Le fichier des dépendances de sources écrit par `rustc`.
    #[must_use]
    pub fn dep_info(&self, deps_dir: &Path) -> PathBuf {
        deps_dir.join(format!("{}-{}.d", self.crate_name, self.hash))
    }
}

/// Le graphe, dans un ordre où chaque unité suit ses dépendances.
#[derive(Debug)]
pub struct Graph {
    pub units: Vec<Unit>,
    /// `<target-dir>/<cible>/<profil>/deps`.
    pub deps_dir: PathBuf,
}

/// Ce qui règle toutes les unités.
pub struct Settings<'a> {
    pub target: &'a str,
    pub target_dir: &'a Path,
    pub profile: &'a Profile,
    pub rustflags: &'a [String],
}

fn short_hash(parts: &[&str]) -> String {
    let mut h = Sha256Stream::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update(&[0]);
    }
    h.finalize()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn profile_flags(p: &Profile) -> Vec<String> {
    let mut a = Vec::new();
    let mut c = |s: String| {
        a.push("-C".to_owned());
        a.push(s);
    };
    if p.opt_level != "0" {
        c(format!("opt-level={}", p.opt_level));
    }
    if p.panic_abort {
        c("panic=abort".into());
    }
    c("embed-bitcode=no".into());
    if let Some(n) = p.codegen_units {
        c(format!("codegen-units={n}"));
    }
    if let Some(d) = &p.debuginfo {
        c(format!("debuginfo={d}"));
    }
    a
}

/// Après les lints : ce qui s'écarte des réglages par défaut de `rustc`.
fn assertion_flags(p: &Profile) -> Vec<String> {
    let mut a = Vec::new();
    if p.debug_assertions != (p.opt_level == "0") {
        a.push("-C".into());
        a.push(format!(
            "debug-assertions={}",
            if p.debug_assertions { "on" } else { "off" }
        ));
    }
    if p.overflow_checks != p.debug_assertions {
        a.push("-C".into());
        a.push(format!(
            "overflow-checks={}",
            if p.overflow_checks { "on" } else { "off" }
        ));
    }
    a
}

/// Construit le graphe des unités activées.
///
/// # Errors
///
/// Paquet sans bibliothèque, script de construction ou macro procédurale
/// (pas encore), cycle, manifeste illisible.
pub fn graph(plan: &Plan, act: &Activation, s: &Settings<'_>) -> Result<Graph, String> {
    let root_manifest = manifest::read(&plan.root.join("Cargo.toml"))?;
    let profile_dir = s.target_dir.join(s.target).join(s.profile.dir);
    let deps_dir = profile_dir.join("deps");
    let host_deps = s.target_dir.join(s.profile.dir).join("deps");

    // Ordre : dépendances d'abord, puis par identifiant (déterministe).
    let mut order: Vec<String> = Vec::new();
    let mut state: BTreeMap<&str, bool> = BTreeMap::new();
    fn visit<'p>(
        plan: &'p Plan,
        act: &'p Activation,
        id: &'p str,
        state: &mut BTreeMap<&'p str, bool>,
        order: &mut Vec<String>,
    ) -> Result<(), String> {
        match state.get(id) {
            Some(true) => return Ok(()),
            Some(false) => return Err(format!("dependency cycle through `{id}`")),
            None => {}
        }
        state.insert(id, false);
        for &i in &act.deps[id] {
            let d = &plan.packages[id].declared[i];
            if let Some(e) = plan.edge_for(id, d) {
                visit(plan, act, &e.to, state, order)?;
            }
        }
        state.insert(id, true);
        order.push(id.to_owned());
        Ok(())
    }
    for id in act.features.keys() {
        visit(plan, act, id, &mut state, &mut order)?;
    }

    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut units: Vec<Unit> = Vec::new();
    for id in order {
        let pkg = &plan.packages[&id];
        if pkg.outside {
            return Err(format!(
                "`{}` is outside the workspace (vendor/ not supported yet)",
                pkg.name
            ));
        }
        if pkg.has_build_script() {
            return Err(format!("`{}`: build.rs not supported yet", pkg.name));
        }
        let lib = pkg
            .lib()
            .ok_or_else(|| format!("`{}` has no library", pkg.name))?;
        if lib.crate_types.iter().any(|t| t != "lib" && t != "rlib") {
            return Err(format!(
                "`{}`: crate type {:?} not supported yet",
                pkg.name, lib.crate_types
            ));
        }
        let crate_name = lib.name.replace('-', "_");
        let features: Vec<&String> = act.features[&id].iter().collect();
        let mut deps: Vec<(usize, String)> = act.deps[&id]
            .iter()
            .filter_map(|&i| plan.edge_for(&id, &pkg.declared[i]))
            .map(|e| (index[&e.to], e.extern_name.clone()))
            .collect();
        deps.sort_by(|a, b| a.1.cmp(&b.1));
        deps.dedup();

        let dep_hashes: Vec<&str> = deps.iter().map(|(u, _)| units[*u].hash.as_str()).collect();
        let feature_list: Vec<&str> = features.iter().map(|f| f.as_str()).collect();
        let hash = short_hash(
            &[
                &[id.as_str(), s.target, s.profile.dir][..],
                &feature_list,
                &dep_hashes,
            ]
            .concat(),
        );

        let manifest_table = manifest::read(&plan.root.join(&pkg.dir).join("Cargo.toml"))?;
        let mut args: Vec<String> = vec![
            "--crate-name".into(),
            crate_name.clone(),
            format!("--edition={}", lib.edition),
            lib.src.display().to_string(),
            "--crate-type".into(),
            "lib".into(),
            "--emit=dep-info,metadata,link".into(),
        ];
        args.extend(profile_flags(s.profile));
        args.extend(manifest::lint_flags(&manifest_table, &root_manifest)?);
        args.extend(assertion_flags(s.profile));
        for f in &features {
            args.push("--cfg".into());
            args.push(format!("feature=\"{f}\""));
        }
        args.push("--check-cfg".into());
        args.push("cfg(docsrs,test)".into());
        let declared: Vec<String> = pkg
            .features
            .keys()
            .map(|f| format!("\"{f}\""))
            .chain(implicit_features(plan, &id).map(|f| format!("\"{f}\"")))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        args.push("--check-cfg".into());
        args.push(format!("cfg(feature, values({}))", declared.join(", ")));
        args.extend([
            "-C".into(),
            format!("metadata={hash}"),
            "-C".into(),
            format!("extra-filename=-{hash}"),
            "--out-dir".into(),
            deps_dir.display().to_string(),
            "--target".into(),
            s.target.into(),
        ]);
        if let Some(strip) = &s.profile.strip {
            args.extend(["-C".into(), format!("strip={strip}")]);
        }
        if s.profile.incremental && pkg.member {
            args.extend([
                "-C".into(),
                format!("incremental={}", profile_dir.join("incremental").display()),
            ]);
        }
        args.extend([
            "-L".into(),
            format!("dependency={}", deps_dir.display()),
            "-L".into(),
            format!("dependency={}", host_deps.display()),
        ]);
        for (u, name) in &deps {
            args.push("--extern".into());
            args.push(format!("{name}={}", units[*u].rmeta(&deps_dir).display()));
        }
        args.extend(s.rustflags.iter().cloned());

        index.insert(id.clone(), units.len());
        units.push(Unit {
            package: pkg.name.clone(),
            crate_name,
            hash,
            deps,
            args,
        });
    }
    Ok(Graph { units, deps_dir })
}

/// Les dépendances optionnelles qui sont des fonctionnalités implicites.
fn implicit_features<'a>(plan: &'a Plan, id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let pkg = &plan.packages[id];
    pkg.declared
        .iter()
        .filter(|d| d.optional)
        .map(|d| d.local.as_str())
        .filter(move |name| {
            let explicit = format!("dep:{name}");
            !pkg.features.values().flatten().any(|e| *e == explicit)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// L'empreinte de nommage est un SHA-256 tronqué des parties, chacune
    /// suivie d'un zéro : la même valeur qu'en 0.14.0 (référence calculée
    /// à part, `hashlib.sha256(b"essai-a\0x86_64-unknown-none\0")`).
    #[test]
    fn empreinte_de_nommage_stable() {
        assert_eq!(
            short_hash(&["essai-a", "x86_64-unknown-none"]),
            "190783baa156ecb2"
        );
    }
}
