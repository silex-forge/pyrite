//! Les fonctionnalités, résolues comme le résolveur 2 de Cargo pour une
//! construction ordinaire avec `--target` : les dépendances de
//! développement ne comptent pas (`cargo metadata` unifie pourtant leurs
//! fonctionnalités), et ce qui sert à construire (scripts de construction,
//! leurs dépendances) est résolu à part, pour l'hôte : un paquet a les
//! mêmes fonctionnalités partout où il est employé dans un même contexte
//! (cible ou hôte), pas d'un contexte à l'autre.
//!
//! Règles d'une entrée de `[features]` : `dep:x` active la dépendance
//! optionnelle `x` ; `x/f` active `x` (même optionnelle) et sa
//! fonctionnalité `f` ; `x?/f` active `f` seulement si `x` l'est (avant ou
//! après) ; un autre nom est une fonctionnalité du même paquet. Une
//! dépendance optionnelle jamais nommée par `dep:` est aussi une
//! fonctionnalité implicite de son nom. Ces règles valent pour les
//! dépendances normales et de construction d'un paquet.

use std::collections::{BTreeMap, BTreeSet};

use crate::plan::{Declared, DepKind, Plan};

/// Contexte d'un paquet : construit pour la cible, ou pour l'hôte (script
/// de construction et ses dépendances).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Ctx {
    Target,
    Host,
}

/// Un paquet dans un contexte.
pub type Key = (Ctx, String);

/// Ce qui est activé : par paquet et contexte, ses fonctionnalités et ses
/// dépendances (indices dans `declared`, normales et de construction).
#[derive(Debug, Default)]
pub struct Activation {
    pub features: BTreeMap<Key, BTreeSet<String>>,
    pub deps: BTreeMap<Key, BTreeSet<usize>>,
    /// `x?/f` en attente de `x`, par paquet : (nom local, fonctionnalité).
    weak: BTreeMap<Key, Vec<(String, String)>>,
    /// Paquets dont les dépendances de développement comptent (essais
    /// demandés par `sbuild test`).
    dev: std::collections::BTreeSet<Key>,
}

/// Ce que l'on demande d'un paquet racine.
#[derive(Debug, Clone)]
pub struct Request {
    pub package: String,
    pub features: Vec<String>,
    pub default_features: bool,
    /// Ses essais aussi : ses dépendances de développement comptent.
    pub dev: bool,
}

/// Résout les fonctionnalités et les dépendances à partir de `roots`
/// (construits pour la cible).
///
/// # Errors
///
/// Fonctionnalité inconnue, dépendance absente du plan.
pub fn resolve(plan: &Plan, roots: &[Request]) -> Result<Activation, String> {
    let mut act = Activation::default();
    for r in roots {
        let key = (Ctx::Target, plan.by_name(&r.package)?.id.clone());
        if r.dev {
            act.dev.insert(key.clone());
        }
        activate_package(plan, &mut act, &key)?;
        if r.default_features {
            activate_default(plan, &mut act, &key)?;
        }
        for f in &r.features {
            activate(plan, &mut act, &key, f)?;
        }
    }
    Ok(act)
}

/// Une dépendance qui compte pour une construction (pas de développement).
fn counts(d: &Declared) -> bool {
    d.kind != DepKind::Dev
}

/// Le contexte de la dépendance `d` d'un paquet du contexte `ctx`.
#[must_use]
pub fn dep_ctx(ctx: Ctx, d: &Declared) -> Ctx {
    if d.kind == DepKind::Build {
        Ctx::Host
    } else {
        ctx
    }
}

fn implicit(plan: &Plan, id: &str, name: &str) -> bool {
    let p = &plan.packages[id];
    let explicit = format!("dep:{name}");
    p.declared
        .iter()
        .any(|d| counts(d) && d.optional && d.local == name)
        && !p.features.values().flatten().any(|e| *e == explicit)
}

fn activate_package(plan: &Plan, act: &mut Activation, key: &Key) -> Result<(), String> {
    if act.features.contains_key(key) {
        return Ok(());
    }
    act.features.insert(key.clone(), BTreeSet::new());
    act.deps.insert(key.clone(), BTreeSet::new());
    let dev = act.dev.contains(key);
    let required: Vec<usize> = plan.packages[&key.1]
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| (counts(d) || dev) && !d.optional)
        .map(|(i, _)| i)
        .collect();
    for i in required {
        enable_dep(plan, act, key, i)?;
    }
    Ok(())
}

fn activate_default(plan: &Plan, act: &mut Activation, key: &Key) -> Result<(), String> {
    if plan.packages[&key.1].features.contains_key("default") {
        activate(plan, act, key, "default")?;
    }
    Ok(())
}

/// Active la fonctionnalité `f` du paquet `key`.
fn activate(plan: &Plan, act: &mut Activation, key: &Key, f: &str) -> Result<(), String> {
    let pkg = &plan.packages[&key.1];
    if let Some((dep, feature)) = f.split_once('/') {
        let (dep, weak) = dep.strip_suffix('?').map_or((dep, false), |d| (d, true));
        return dep_feature(plan, act, key, dep, feature, weak);
    }
    if let Some(dep) = f.strip_prefix("dep:") {
        return enable_named(plan, act, key, dep);
    }
    if let Some(entries) = pkg.features.get(f) {
        if !act
            .features
            .get_mut(key)
            .is_some_and(|s| s.insert(f.to_owned()))
        {
            return Ok(());
        }
        for e in entries.clone() {
            activate(plan, act, key, &e)?;
        }
        return Ok(());
    }
    if implicit(plan, &key.1, f) {
        act.features.get_mut(key).map(|s| s.insert(f.to_owned()));
        return enable_named(plan, act, key, f);
    }
    Err(format!("package `{}` has no feature `{f}`", pkg.name))
}

fn named(plan: &Plan, id: &str, dep: &str) -> Vec<usize> {
    plan.packages[id]
        .declared
        .iter()
        .enumerate()
        .filter(|(_, d)| counts(d) && d.local == dep)
        .map(|(i, _)| i)
        .collect()
}

/// `dep/feature` ou `dep?/feature`.
fn dep_feature(
    plan: &Plan,
    act: &mut Activation,
    key: &Key,
    dep: &str,
    feature: &str,
    weak: bool,
) -> Result<(), String> {
    let pkg = &plan.packages[&key.1];
    let indices = named(plan, &key.1, dep);
    if indices.is_empty() {
        return Err(format!("package `{}` has no dependency `{dep}`", pkg.name));
    }
    let enabled = indices.iter().any(|i| act.deps[key].contains(i));
    if weak && !enabled {
        act.weak
            .entry(key.clone())
            .or_default()
            .push((dep.to_owned(), feature.to_owned()));
        return Ok(());
    }
    // `x/f` sur une optionnelle l'active, et la fonctionnalité implicite
    // `x` avec elle si elle existe.
    if !weak && implicit(plan, &key.1, dep) {
        act.features.get_mut(key).map(|s| s.insert(dep.to_owned()));
    }
    for i in indices {
        // Une dépendance d'une autre plateforme n'est pas dans le plan.
        let Some(to) = target_of(plan, key, i)? else {
            continue;
        };
        enable_dep(plan, act, key, i)?;
        activate(plan, act, &to, feature)?;
    }
    Ok(())
}

fn enable_named(plan: &Plan, act: &mut Activation, key: &Key, dep: &str) -> Result<(), String> {
    let indices = named(plan, &key.1, dep);
    if indices.is_empty() {
        return Err(format!(
            "package `{}` has no dependency `{dep}`",
            plan.packages[&key.1].name
        ));
    }
    for i in indices {
        enable_dep(plan, act, key, i)?;
    }
    Ok(())
}

/// Le paquet visé par la dépendance `i` de `key`, dans son contexte ;
/// `None` pour une dépendance d'une autre plateforme (absente du plan
/// filtré).
fn target_of(plan: &Plan, key: &Key, i: usize) -> Result<Option<Key>, String> {
    let d = &plan.packages[&key.1].declared[i];
    match plan.edge_for(&key.1, d) {
        Some(e) => Ok(Some((dep_ctx(key.0, d), e.to.clone()))),
        None if d.platform.is_some() => Ok(None),
        None => Err(format!(
            "dependency `{}` of `{}` is not in the plan (make it with --all-features)",
            d.local, plan.packages[&key.1].name
        )),
    }
}

/// Active la dépendance `i` du paquet `key`, si elle vaut pour la cible.
fn enable_dep(plan: &Plan, act: &mut Activation, key: &Key, i: usize) -> Result<(), String> {
    let d = plan.packages[&key.1].declared[i].clone();
    let Some(to) = target_of(plan, key, i)? else {
        return Ok(());
    };
    let first = act.deps.get_mut(key).is_some_and(|s| s.insert(i));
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
            .get_mut(key)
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
            r#"{{"id": "{name}", "name": "{name}", "version": "0.1.0", "manifest_path": "/w/{name}/Cargo.toml",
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
        act.features[&(Ctx::Target, id.to_owned())]
            .iter()
            .map(String::as_str)
            .collect()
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
                dev: false,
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
                dev: false,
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
                dev: false,
            }],
        )
        .unwrap();
        assert!(!act.features.contains_key(&(Ctx::Target, "c".to_owned())));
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
                dev: false,
            }],
        )
        .unwrap_err();
        assert!(err.contains("no feature `nulle`"));
    }

    /// a → b (normale, sans défaut) et a build→ b (`z`) ; b → c
    /// optionnelle par `y` : côté hôte, b a `z` et ses défauts, pas côté
    /// cible ; c n'existe que côté hôte.
    #[test]
    fn construction_a_part() {
        let a = pkg(
            "a",
            "",
            &[
                dep("b", "null", false, false, ""),
                dep("b", r#""build""#, false, true, r#""z""#),
            ]
            .join(","),
        );
        let b = pkg(
            "b",
            r#""default": ["y"], "y": ["dep:c"], "z": []"#,
            &dep("c", "null", true, true, ""),
        );
        let c = pkg("c", "", "");
        let json = format!(
            r#"{{"workspace_root": "/w", "workspace_members": ["a", "b", "c"],
                "packages": [{a}, {b}, {c}],
                "resolve": {{"nodes": [{}, {}, {}]}}}}"#,
            node("a", &[("b", "null")]),
            node("b", &[("c", "null")]),
            node("c", &[])
        )
        .replacen(
            r#"{"name": "b", "pkg": "b", "dep_kinds": [{"kind": null, "target": null}]}"#,
            r#"{"name": "b", "pkg": "b", "dep_kinds": [{"kind": null, "target": null}, {"kind": "build", "target": null}]}"#,
            1,
        );
        let plan = Plan::parse(&json, Path::new("/w")).unwrap();
        let act = resolve(
            &plan,
            &[Request {
                package: "a".into(),
                features: vec![],
                default_features: true,
                dev: false,
            }],
        )
        .unwrap();
        assert!(features(&act, "b").is_empty());
        let host = |id: &str| -> Vec<&str> {
            act.features[&(Ctx::Host, id.to_owned())]
                .iter()
                .map(String::as_str)
                .collect()
        };
        assert_eq!(host("b"), ["default", "y", "z"]);
        assert!(host("c").is_empty());
        assert!(!act.features.contains_key(&(Ctx::Target, "c".to_owned())));
        assert_eq!(act.deps[&(Ctx::Target, "a".to_owned())].len(), 2);
    }
}
