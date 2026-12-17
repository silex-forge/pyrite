//! Les fonctionnalités, résolues comme le résolveur 2 de Cargo pour une
//! construction ordinaire : seules les dépendances normales comptent (pas
//! celles de développement, dont `cargo metadata` unifie pourtant les
//! fonctionnalités), un paquet a les mêmes fonctionnalités partout où il
//! est employé pour la cible.
//!
//! Règles d'une entrée de `[features]` : `dep:x` active la dépendance
//! optionnelle `x` ; `x/f` active `x` (même optionnelle) et sa
//! fonctionnalité `f` ; `x?/f` active `f` seulement si `x` l'est (avant ou
//! après) ; un autre nom est une fonctionnalité du même paquet. Une
//! dépendance optionnelle jamais nommée par `dep:` est aussi une
//! fonctionnalité implicite de son nom.

use std::collections::{BTreeMap, BTreeSet};

use crate::plan::{Declared, DepKind, Plan};

/// Ce qui est activé : par paquet, ses fonctionnalités et ses dépendances
/// (indices dans `declared`).
#[derive(Debug, Default)]
pub struct Activation {
    pub features: BTreeMap<String, BTreeSet<String>>,
    pub deps: BTreeMap<String, BTreeSet<usize>>,
    /// `x?/f` en attente de `x`, par paquet : (nom local, fonctionnalité).
    weak: BTreeMap<String, Vec<(String, String)>>,
}

/// Ce que l'on demande d'un paquet racine.
#[derive(Debug, Clone)]
pub struct Request {
    pub package: String,
    pub features: Vec<String>,
    pub default_features: bool,
}

/// Résout les fonctionnalités et les dépendances à partir de `roots`.
///
/// # Errors
///
/// Fonctionnalité inconnue, dépendance absente du plan.
pub fn resolve(plan: &Plan, roots: &[Request]) -> Result<Activation, String> {
    let mut act = Activation::default();
    for r in roots {
        let id = plan.by_name(&r.package)?.id.clone();
        activate_package(plan, &mut act, &id)?;
        if r.default_features {
            activate_default(plan, &mut act, &id)?;
        }
        for f in &r.features {
            activate(plan, &mut act, &id, f)?;
        }
    }
    Ok(act)
}

fn normal(d: &Declared) -> bool {
    d.kind == DepKind::Normal
}

fn implicit(plan: &Plan, id: &str, name: &str) -> bool {
    let p = &plan.packages[id];
    let explicit = format!("dep:{name}");
    p.declared
        .iter()
        .any(|d| normal(d) && d.optional && d.local == name)
        && !p.features.values().flatten().any(|e| *e == explicit)
}

fn activate_package(plan: &Plan, act: &mut Activation, id: &str) -> Result<(), String> {
    if act.features.contains_key(id) {
        return Ok(());
    }
    act.features.insert(id.to_owned(), BTreeSet::new());
    act.deps.insert(id.to_owned(), BTreeSet::new());
    let required: Vec<usize> = plan.packages[id]
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| normal(d) && !d.optional)
        .map(|(i, _)| i)
        .collect();
    for i in required {
        enable_dep(plan, act, id, i)?;
    }
    Ok(())
}

fn activate_default(plan: &Plan, act: &mut Activation, id: &str) -> Result<(), String> {
    if plan.packages[id].features.contains_key("default") {
        activate(plan, act, id, "default")?;
    }
    Ok(())
}

/// Active la fonctionnalité `f` du paquet `id`.
fn activate(plan: &Plan, act: &mut Activation, id: &str, f: &str) -> Result<(), String> {
    let pkg = &plan.packages[id];
    if let Some((dep, feature)) = f.split_once('/') {
        let (dep, weak) = dep.strip_suffix('?').map_or((dep, false), |d| (d, true));
        return dep_feature(plan, act, id, dep, feature, weak);
    }
    if let Some(dep) = f.strip_prefix("dep:") {
        return enable_named(plan, act, id, dep);
    }
    if let Some(entries) = pkg.features.get(f) {
        if !act
            .features
            .get_mut(id)
            .is_some_and(|s| s.insert(f.to_owned()))
        {
            return Ok(());
        }
        for e in entries.clone() {
            activate(plan, act, id, &e)?;
        }
        return Ok(());
    }
    if implicit(plan, id, f) {
        act.features.get_mut(id).map(|s| s.insert(f.to_owned()));
        return enable_named(plan, act, id, f);
    }
    Err(format!("package `{}` has no feature `{f}`", pkg.name))
}

/// `dep/feature` ou `dep?/feature`.
fn dep_feature(
    plan: &Plan,
    act: &mut Activation,
    id: &str,
    dep: &str,
    feature: &str,
    weak: bool,
) -> Result<(), String> {
    let pkg = &plan.packages[id];
    let indices: Vec<usize> = pkg
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| normal(d) && d.local == dep)
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() {
        return Err(format!("package `{}` has no dependency `{dep}`", pkg.name));
    }
    let enabled = indices.iter().any(|i| act.deps[id].contains(i));
    if weak && !enabled {
        act.weak
            .entry(id.to_owned())
            .or_default()
            .push((dep.to_owned(), feature.to_owned()));
        return Ok(());
    }
    // `x/f` sur une optionnelle l'active, et la fonctionnalité implicite
    // `x` avec elle si elle existe.
    if !weak && implicit(plan, id, dep) {
        act.features.get_mut(id).map(|s| s.insert(dep.to_owned()));
    }
    for i in indices {
        enable_dep(plan, act, id, i)?;
        let to = target_of(plan, id, i)?;
        activate(plan, act, &to, feature)?;
    }
    Ok(())
}

fn enable_named(plan: &Plan, act: &mut Activation, id: &str, dep: &str) -> Result<(), String> {
    let indices: Vec<usize> = plan.packages[id]
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| normal(d) && d.local == dep)
        .map(|(i, _)| i)
        .collect();
    if indices.is_empty() {
        return Err(format!(
            "package `{}` has no dependency `{dep}`",
            plan.packages[id].name
        ));
    }
    for i in indices {
        enable_dep(plan, act, id, i)?;
    }
    Ok(())
}

fn target_of(plan: &Plan, id: &str, i: usize) -> Result<String, String> {
    let d = &plan.packages[id].declared[i];
    plan.edge_for(id, d).map(|e| e.to.clone()).ok_or_else(|| {
        format!(
            "dependency `{}` of `{}` is not in the plan (make it with --all-features)",
            d.local, plan.packages[id].name
        )
    })
}

/// Active la dépendance `i` du paquet `id`, si elle vaut pour la cible.
fn enable_dep(plan: &Plan, act: &mut Activation, id: &str, i: usize) -> Result<(), String> {
    let d = plan.packages[id].declared[i].clone();
    // Une dépendance d'une autre plateforme n'est pas dans le plan filtré.
    if d.platform.is_some() && plan.edge_for(id, &d).is_none() {
        return Ok(());
    }
    let to = target_of(plan, id, i)?;
    let first = act.deps.get_mut(id).is_some_and(|s| s.insert(i));
    activate_package(plan, act, &to)?;
    if d.default_features {
        activate_default(plan, act, &to)?;
    }
    for f in &d.features {
        activate(plan, act, &to, f)?;
    }
    if first {
        let pending: Vec<(String, String)> = act
            .weak
            .get_mut(id)
            .map(|w| {
                let (now, later) = std::mem::take(w)
                    .into_iter()
                    .partition(|(n, _)| *n == d.local);
                *w = later;
                now
            })
            .unwrap_or_default();
        for (_, f) in pending {
            activate(plan, act, &to, &f)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn pkg(name: &str, features: &str, deps: &str) -> String {
        format!(
            r#"{{"id": "{name}", "name": "{name}", "manifest_path": "/w/{name}/Cargo.toml",
              "targets": [{{"name": "{name}", "kind": ["lib"], "crate_types": ["lib"],
                           "edition": "2021", "src_path": "/w/{name}/src/lib.rs"}}],
              "features": {{{features}}}, "dependencies": [{deps}]}}"#
        )
    }

    fn dep(name: &str, kind: &str, optional: bool, default: bool, features: &str) -> String {
        format!(
            r#"{{"name": "{name}", "kind": {kind}, "optional": {optional},
                "uses_default_features": {default}, "features": [{features}], "target": null}}"#
        )
    }

    fn node(id: &str, deps: &[(&str, &str)]) -> String {
        let deps: Vec<String> = deps
            .iter()
            .map(|(to, kind)| {
                format!(r#"{{"name": "{to}", "pkg": "{to}", "dep_kinds": [{{"kind": {kind}, "target": null}}]}}"#)
            })
            .collect();
        format!(r#"{{"id": "{id}", "deps": [{}]}}"#, deps.join(","))
    }

    /// a → b (sans défaut, `x`), a → c optionnelle (`dep:c`), a dev→ b
    /// (`dev`) ; c → b (défaut) ; `plus` de a : `c?/plus`.
    fn plan() -> Plan {
        let a = pkg(
            "a",
            r#""default": ["avec-c"], "avec-c": ["dep:c", "b/x"], "plus": ["c?/plus"]"#,
            &[
                dep("b", "null", false, false, ""),
                dep("c", "null", true, true, ""),
                dep("b", r#""dev""#, false, true, r#""dev""#),
            ]
            .join(","),
        );
        let b = pkg(
            "b",
            r#""default": ["y"], "x": [], "y": [], "z": [], "dev": []"#,
            "",
        );
        let c = pkg(
            "c",
            r#""plus": ["b/z"]"#,
            &dep("b", "null", false, true, ""),
        );
        let json = format!(
            r#"{{"workspace_root": "/w", "workspace_members": ["a", "b", "c"],
                "packages": [{a}, {b}, {c}],
                "resolve": {{"nodes": [{}, {}, {}]}}}}"#,
            node("a", &[("b", "null"), ("c", "null")]),
            node("b", &[]),
            node("c", &[("b", "null")])
        );
        // Le lien de développement a → b porte les deux genres.
        let json = json.replacen(
            r#"{"name": "b", "pkg": "b", "dep_kinds": [{"kind": null, "target": null}]}"#,
            r#"{"name": "b", "pkg": "b", "dep_kinds": [{"kind": null, "target": null}, {"kind": "dev", "target": null}]}"#,
            1,
        );
        Plan::parse(&json, Path::new("/w")).unwrap()
    }

    fn features<'a>(act: &'a Activation, id: &str) -> Vec<&'a str> {
        act.features[id].iter().map(String::as_str).collect()
    }

    #[test]
    fn par_defaut() {
        let plan = plan();
        let act = resolve(
            &plan,
            &[Request {
                package: "a".into(),
                features: vec![],
                default_features: true,
            }],
        )
        .unwrap();
        assert_eq!(features(&act, "a"), ["avec-c", "default"]);
        // `dev` (dépendance de développement) n'est pas unifiée.
        assert_eq!(features(&act, "b"), ["default", "x", "y"]);
        assert!(features(&act, "c").is_empty());
    }

    #[test]
    fn faible_puis_active() {
        let plan = plan();
        let act = resolve(
            &plan,
            &[Request {
                package: "a".into(),
                features: vec!["plus".into()],
                default_features: true,
            }],
        )
        .unwrap();
        assert_eq!(features(&act, "c"), ["plus"]);
        assert_eq!(features(&act, "b"), ["default", "x", "y", "z"]);
    }

    #[test]
    fn faible_seule() {
        let plan = plan();
        let act = resolve(
            &plan,
            &[Request {
                package: "a".into(),
                features: vec!["plus".into()],
                default_features: false,
            }],
        )
        .unwrap();
        assert!(!act.features.contains_key("c"));
        assert!(features(&act, "b").is_empty());
    }

    #[test]
    fn inconnue() {
        let plan = plan();
        let err = resolve(
            &plan,
            &[Request {
                package: "a".into(),
                features: vec!["nulle".into()],
                default_features: true,
            }],
        )
        .unwrap_err();
        assert!(err.contains("no feature `nulle`"));
    }
}
