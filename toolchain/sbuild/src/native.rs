//! Le plan sans `cargo` : ce que `cargo metadata --format-version 1
//! --locked --all-features --filter-platform <cible>` écrirait, fait par
//! `sbuild` lui-même à partir des `Cargo.toml`, de `Cargo.lock` et de
//! `vendor/` (sources remplacées par `cargo vendor` dans
//! `.cargo/config.toml`). Seul ce que lit [`crate::plan::Plan`] est écrit.
//!
//! Résolution : le verrou dit quelle version de chaque dépendance d'un
//! registre est prise (`dependencies` de l'entrée du paquet) ; une
//! dépendance par chemin est le paquet de ce dossier. Toutes les
//! fonctionnalités sont activées (`--all-features`), les dépendances de
//! développement des seuls membres sont suivies, celles d'une autre
//! plateforme sont gardées dans `dependencies` mais pas dans `resolve`.
//!
//! Les identifiants suivent ceux de cargo : `path+file://<dossier>#…` et
//! `registry+<index>#<nom>@<version>`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use toml::Table;

use crate::cfg::Cfg;
use crate::manifest;

/// L'index de crates.io, source des paquets copiés par `cargo vendor`.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// Une entrée de `Cargo.lock`.
#[derive(Debug, Clone)]
struct Locked {
    name: String,
    version: String,
    /// `nom`, `nom version` ou `nom version (source)`.
    dependencies: Vec<String>,
}

fn read_lock(root: &Path) -> Result<Vec<Locked>, String> {
    let lock = manifest::read(&root.join("Cargo.lock"))?;
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .ok_or("Cargo.lock: no package")?;
    packages
        .iter()
        .map(|p| {
            let s = |k: &str| p.get(k).and_then(toml::Value::as_str).map(str::to_owned);
            Ok(Locked {
                name: s("name").ok_or("Cargo.lock: package without name")?,
                version: s("version").ok_or("Cargo.lock: package without version")?,
                dependencies: p
                    .get("dependencies")
                    .and_then(toml::Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(toml::Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// Le dossier `vendor/` déclaré par `.cargo/config.toml`, s'il y en a un.
fn vendor_dir(root: &Path) -> Result<Option<PathBuf>, String> {
    let path = root.join(".cargo/config.toml");
    if !path.exists() {
        return Ok(None);
    }
    let config = manifest::read(&path)?;
    let Some(sources) = config.get("source").and_then(toml::Value::as_table) else {
        return Ok(None);
    };
    let replaced = sources
        .get("crates-io")
        .and_then(|s| s.get("replace-with"))
        .and_then(toml::Value::as_str);
    let Some(name) = replaced else {
        return Ok(None);
    };
    Ok(sources
        .get(name)
        .and_then(|s| s.get("directory"))
        .and_then(toml::Value::as_str)
        .map(|d| root.join(d)))
}

/// Une dépendance déclarée, réunie à sa déclaration de l'espace de
/// travail (`workspace = true`).
#[derive(Debug, Clone)]
struct Dep {
    package: String,
    rename: Option<String>,
    kind: Option<&'static str>,
    optional: bool,
    default_features: bool,
    features: Vec<String>,
    target: Option<String>,
    path: Option<PathBuf>,
}

/// Un paquet lu.
#[derive(Debug, Clone)]
struct Manifest {
    id: String,
    name: String,
    version: String,
    dir: PathBuf,
    source: Option<String>,
    table: Table,
    deps: Vec<Dep>,
}

/// Ce que l'espace de travail donne en héritage.
struct Workspace {
    root: PathBuf,
    package: Table,
    dependencies: Table,
}

impl Workspace {
    fn inherited(&self, key: &str) -> Option<toml::Value> {
        self.package.get(key).cloned()
    }
}

/// La valeur `key` de `[package]`, héritée si `key.workspace = true`.
fn package_value(table: &Table, ws: Option<&Workspace>, key: &str) -> Option<toml::Value> {
    let v = table.get("package")?.get(key)?;
    if v.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
        return ws.and_then(|w| w.inherited(key));
    }
    Some(v.clone())
}

fn package_string(table: &Table, ws: Option<&Workspace>, key: &str) -> Option<String> {
    package_value(table, ws, key).and_then(|v| v.as_str().map(str::to_owned))
}

/// L'identifiant de cargo pour un paquet par chemin.
fn path_id(dir: &Path, name: &str, version: &str) -> String {
    let url = format!("path+file://{}", dir.display());
    if dir.file_name().is_some_and(|n| n == name) {
        format!("{url}#{version}")
    } else {
        format!("{url}#{name}@{version}")
    }
}

fn read_deps(table: &Table, dir: &Path, ws: Option<&Workspace>) -> Result<Vec<Dep>, String> {
    let mut out = Vec::new();
    let mut section = |deps: &toml::Value, kind: Option<&'static str>, target: Option<&str>| {
        let Some(deps) = deps.as_table() else {
            return Ok::<(), String>(());
        };
        for (local, spec) in deps {
            let mut spec = match spec {
                toml::Value::String(_) => Table::new(),
                toml::Value::Table(t) => t.clone(),
                _ => return Err(format!("dependency `{local}`: bad value")),
            };
            let mut base_dir = dir.to_path_buf();
            if spec.get("workspace").and_then(toml::Value::as_bool) == Some(true) {
                let ws = ws.ok_or_else(|| {
                    format!("`{local}`: workspace dependency outside a workspace")
                })?;
                let from = match ws.dependencies.get(local) {
                    Some(toml::Value::Table(t)) => t.clone(),
                    Some(toml::Value::String(_)) => Table::new(),
                    _ => return Err(format!("`{local}`: not in [workspace.dependencies]")),
                };
                // Les fonctionnalités s'ajoutent ; le reste vient de
                // l'espace de travail, `optional` du membre.
                let mut merged = from.clone();
                let mut features: Vec<toml::Value> = from
                    .get("features")
                    .and_then(toml::Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                features.extend(
                    spec.get("features")
                        .and_then(toml::Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                );
                merged.insert("features".into(), toml::Value::Array(features));
                if let Some(o) = spec.get("optional") {
                    merged.insert("optional".into(), o.clone());
                }
                spec = merged;
                base_dir.clone_from(&ws.root);
            }
            let flag = |k: &str, default: bool| {
                spec.get(k)
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(default)
            };
            let package = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(local)
                .to_owned();
            out.push(Dep {
                rename: (package != *local).then(|| local.clone()),
                package,
                kind,
                optional: flag("optional", false),
                default_features: flag("default-features", flag("default_features", true)),
                features: spec
                    .get("features")
                    .and_then(toml::Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(toml::Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default(),
                target: target.map(str::to_owned),
                path: spec
                    .get("path")
                    .and_then(toml::Value::as_str)
                    .map(|p| normalize(&base_dir.join(p))),
            });
        }
        Ok(())
    };
    let kinds = [
        ("dependencies", None),
        ("dev-dependencies", Some("dev")),
        ("build-dependencies", Some("build")),
    ];
    for (key, kind) in kinds {
        if let Some(d) = table.get(key) {
            section(d, kind, None)?;
        }
    }
    if let Some(targets) = table.get("target").and_then(toml::Value::as_table) {
        for (platform, t) in targets {
            for (key, kind) in kinds {
                if let Some(d) = t.get(key) {
                    section(d, kind, Some(platform))?;
                }
            }
        }
    }
    Ok(out)
}

/// `a/./b/../c` → `a/c`, sans lire le disque.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Le plan de l'espace de travail `root` pour `target` (`cfg` : ce que
/// `rustc --print cfg --target <cible>` écrit).
///
/// # Errors
///
/// Manifeste ou verrou illisible, dépendance absente du verrou ou de
/// `vendor/`.
pub fn plan(root: &Path, target: &str, cfg: &Cfg) -> Result<Value, String> {
    let root_table = manifest::read(&root.join("Cargo.toml"))?;
    let ws_table = root_table.get("workspace").and_then(toml::Value::as_table);
    let ws = Workspace {
        root: root.to_path_buf(),
        package: ws_table
            .and_then(|w| w.get("package"))
            .and_then(toml::Value::as_table)
            .cloned()
            .unwrap_or_default(),
        dependencies: ws_table
            .and_then(|w| w.get("dependencies"))
            .and_then(toml::Value::as_table)
            .cloned()
            .unwrap_or_default(),
    };
    let lock = read_lock(root)?;
    let vendor = vendor_dir(root)?;

    // Les membres.
    let mut member_dirs: Vec<PathBuf> = Vec::new();
    if root_table.contains_key("package") {
        member_dirs.push(root.to_path_buf());
    }
    for m in ws_table
        .and_then(|w| w.get("members"))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
    {
        if m.contains('*') {
            return Err(format!(
                "workspace member `{m}`: globs not supported by sbuild"
            ));
        }
        member_dirs.push(normalize(&root.join(m)));
    }

    let mut manifests: BTreeMap<String, Manifest> = BTreeMap::new();
    let mut by_dir: BTreeMap<PathBuf, String> = BTreeMap::new();
    let load_path = |dir: &Path| -> Result<Manifest, String> {
        let table = manifest::read(&dir.join("Cargo.toml"))?;
        let name = package_string(&table, Some(&ws), "name")
            .ok_or_else(|| format!("{}: no package name", dir.display()))?;
        let version =
            package_string(&table, Some(&ws), "version").unwrap_or_else(|| "0.0.0".into());
        let deps = read_deps(&table, dir, Some(&ws))?;
        Ok(Manifest {
            id: path_id(dir, &name, &version),
            name,
            version,
            dir: dir.to_path_buf(),
            source: None,
            table,
            deps,
        })
    };
    let mut members = Vec::new();
    let mut queue: Vec<Manifest> = Vec::new();
    for dir in &member_dirs {
        let m = load_path(dir)?;
        members.push(m.id.clone());
        queue.push(m);
    }
    let member_set: BTreeSet<String> = members.iter().cloned().collect();

    let mut nodes: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    while let Some(m) = queue.pop() {
        if manifests.contains_key(&m.id) {
            continue;
        }
        let locked = lock
            .iter()
            .find(|l| l.name == m.name && l.version == m.version);
        let mut edges: BTreeMap<String, (String, Vec<Value>)> = BTreeMap::new();
        for d in &m.deps {
            if d.kind == Some("dev") && !member_set.contains(&m.id) {
                continue;
            }
            // Une dépendance d'une autre plateforme reste déclarée, pas
            // résolue (`--filter-platform`).
            if !d.target.as_deref().is_none_or(|t| cfg.matches(t, target)) {
                continue;
            }
            // Une optionnelle n'est résolue que si une fonctionnalité
            // l'active quelque part : le verrou, fait toutes
            // fonctionnalités des membres actives, la liste alors.
            let in_lock = locked.is_some_and(|l| {
                l.dependencies
                    .iter()
                    .any(|e| e.split(' ').next() == Some(d.package.as_str()))
            });
            if d.optional && !in_lock {
                continue;
            }
            let to = if let Some(dir) = &d.path {
                match by_dir.get(dir) {
                    Some(id) => id.clone(),
                    None => {
                        let dep = load_path(dir)?;
                        by_dir.insert(dir.clone(), dep.id.clone());
                        let id = dep.id.clone();
                        queue.push(dep);
                        id
                    }
                }
            } else {
                let entry = locked
                    .and_then(|l| {
                        l.dependencies
                            .iter()
                            .find(|e| e.split(' ').next() == Some(d.package.as_str()))
                    })
                    .ok_or_else(|| format!("`{}` of `{}`: not in Cargo.lock", d.package, m.name))?;
                let version = match entry.split(' ').nth(1) {
                    Some(v) => v.to_owned(),
                    None => lock
                        .iter()
                        .find(|l| l.name == d.package)
                        .map(|l| l.version.clone())
                        .ok_or_else(|| format!("`{}`: not in Cargo.lock", d.package))?,
                };
                let id = format!("{CRATES_IO}#{}@{version}", d.package);
                if !manifests.contains_key(&id) && !queue.iter().any(|q| q.id == id) {
                    let found = registry_dirs(vendor.as_deref(), &d.package, &version)
                        .into_iter()
                        .find(|dir| {
                            manifest::read(&dir.join("Cargo.toml"))
                                .ok()
                                .and_then(|t| package_string(&t, None, "version"))
                                .as_deref()
                                == Some(version.as_str())
                        });
                    // Sources absentes (ni `vendor/`, ni cache de l'hôte,
                    // comme sous Silex) : un paquet vide hors de la racine,
                    // refusé seulement s'il faut le construire.
                    let (dir, table, deps) = match found {
                        Some(dir) => {
                            let table = manifest::read(&dir.join("Cargo.toml"))?;
                            let deps = read_deps(&table, &dir, None)?;
                            (dir, table, deps)
                        }
                        None => (
                            PathBuf::from(format!("/registry/{}-{version}", d.package)),
                            Table::new(),
                            Vec::new(),
                        ),
                    };
                    queue.push(Manifest {
                        id: id.clone(),
                        name: d.package.clone(),
                        version,
                        dir,
                        source: Some(CRATES_IO.into()),
                        table,
                        deps,
                    });
                }
                id
            };
            let kind_value = json!({"kind": d.kind, "target": d.target});
            let extern_name = match &d.rename {
                Some(r) => r.replace('-', "_"),
                None => lib_name_of(&to, &manifests, &queue)
                    .unwrap_or_else(|| d.package.replace('-', "_")),
            };
            let e = edges
                .entry(to.clone())
                .or_insert_with(|| (extern_name, Vec::new()));
            if !e.1.contains(&kind_value) {
                e.1.push(kind_value);
            }
        }
        let deps: Vec<Value> = edges
            .into_iter()
            .map(|(pkg, (name, kinds))| json!({"name": name, "pkg": pkg, "dep_kinds": kinds}))
            .collect();
        nodes.insert(m.id.clone(), deps);
        manifests.insert(m.id.clone(), m);
    }

    let packages: Vec<Value> = manifests
        .values()
        .map(|m| package_json(m, &ws))
        .collect::<Result<_, _>>()?;
    let nodes: Vec<Value> = nodes
        .into_iter()
        .map(|(id, deps)| json!({"id": id, "deps": deps}))
        .collect();
    Ok(json!({
        "packages": packages,
        "workspace_members": members,
        "workspace_root": root.display().to_string(),
        "resolve": {"nodes": nodes},
    }))
}

/// Où chercher les sources de `name@version` : `vendor/`, sinon le cache
/// du registre de l'hôte (`$CARGO_HOME/registry/src/*/`), absent sous
/// Silex.
fn registry_dirs(vendor: Option<&Path>, name: &str, version: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(v) = vendor {
        dirs.push(v.join(name));
        dirs.push(v.join(format!("{name}-{version}")));
    }
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")));
    if let Some(Ok(entries)) = home.map(|h| std::fs::read_dir(h.join("registry/src"))) {
        let mut indexes: Vec<PathBuf> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
        indexes.sort();
        dirs.extend(
            indexes
                .into_iter()
                .map(|i| i.join(format!("{name}-{version}"))),
        );
    }
    dirs
}

/// Le nom de bibliothèque du paquet `id` (déjà lu ou en attente).
fn lib_name_of(id: &str, done: &BTreeMap<String, Manifest>, queue: &[Manifest]) -> Option<String> {
    let m = done.get(id).or_else(|| queue.iter().find(|q| q.id == id))?;
    Some(lib_name(m))
}

fn lib_name(m: &Manifest) -> String {
    m.table
        .get("lib")
        .and_then(|l| l.get("name"))
        .and_then(toml::Value::as_str)
        .map_or_else(|| m.name.replace('-', "_"), str::to_owned)
}

/// Les exécutables du paquet, comme cargo les trouve : les `[[bin]]`
/// nommés (chemin donné, sinon `src/bin/<nom>.rs` ou `src/main.rs` pour
/// le nom du paquet), puis, sauf `autobins = false`, `src/main.rs` (nom du
/// paquet) et chaque `src/bin/<nom>.rs` ou `src/bin/<nom>/main.rs` que
/// les `[[bin]]` ne nomment pas. Un paquet du registre n'en a pas besoin.
fn bin_targets(m: &Manifest, edition: &str) -> Vec<Value> {
    if m.source.is_some() {
        return Vec::new();
    }
    let declared: Vec<&toml::Table> = m
        .table
        .get("bin")
        .and_then(toml::Value::as_array)
        .map(|a| a.iter().filter_map(toml::Value::as_table).collect())
        .unwrap_or_default();
    let mut found: Vec<(String, PathBuf, String)> = Vec::new();
    for b in &declared {
        let Some(name) = b.get("name").and_then(toml::Value::as_str) else {
            continue;
        };
        let path = match b.get("path").and_then(toml::Value::as_str) {
            Some(p) => m.dir.join(p),
            None if name == m.name => m.dir.join("src/main.rs"),
            None => {
                let file = m.dir.join("src/bin").join(format!("{name}.rs"));
                if file.exists() {
                    file
                } else {
                    m.dir.join("src/bin").join(name).join("main.rs")
                }
            }
        };
        let ed = b
            .get("edition")
            .and_then(toml::Value::as_str)
            .unwrap_or(edition);
        found.push((name.to_owned(), path, ed.to_owned()));
    }
    let auto = package_value(&m.table, None, "autobins")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if auto {
        let mut candidates = Vec::new();
        let main = m.dir.join("src/main.rs");
        if main.exists() {
            candidates.push((m.name.clone(), main));
        }
        if let Ok(entries) = std::fs::read_dir(m.dir.join("src/bin")) {
            let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            entries.sort();
            for p in entries {
                if p.extension().is_some_and(|e| e == "rs") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        candidates.push((stem.to_owned(), p.clone()));
                    }
                } else if p.join("main.rs").exists()
                    && let Some(n) = p.file_name().and_then(|s| s.to_str())
                {
                    candidates.push((n.to_owned(), p.join("main.rs")));
                }
            }
        }
        for (name, path) in candidates {
            let path = normalize(&path);
            if !found
                .iter()
                .any(|(n, p, _)| *n == name || normalize(p) == path)
            {
                found.push((name, path, edition.to_owned()));
            }
        }
    }
    found
        .into_iter()
        .map(|(name, path, ed)| {
            json!({
                "name": name,
                "kind": ["bin"],
                "crate_types": ["bin"],
                "edition": ed,
                "src_path": normalize(&path).display().to_string(),
            })
        })
        .collect()
}

fn package_json(m: &Manifest, ws: &Workspace) -> Result<Value, String> {
    let ws = if m.source.is_none() { Some(ws) } else { None };
    let s = |k: &str| package_string(&m.table, ws, k);
    let edition = s("edition").unwrap_or_else(|| "2015".into());
    let mut targets = Vec::new();
    let lib = m.table.get("lib");
    let lib_path = lib
        .and_then(|l| l.get("path"))
        .and_then(toml::Value::as_str)
        .map(|p| m.dir.join(p))
        .or_else(|| Some(m.dir.join("src/lib.rs")).filter(|p| p.exists()));
    if let Some(path) = lib_path {
        let proc_macro = lib
            .and_then(|l| l.get("proc-macro").or_else(|| l.get("proc_macro")))
            .and_then(toml::Value::as_bool)
            == Some(true);
        let crate_types: Vec<String> = if proc_macro {
            vec!["proc-macro".into()]
        } else {
            lib.and_then(|l| l.get("crate-type").or_else(|| l.get("crate_type")))
                .and_then(toml::Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(toml::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_else(|| vec!["lib".into()])
        };
        let kinds = if proc_macro {
            vec!["proc-macro".to_owned()]
        } else {
            crate_types.clone()
        };
        let lib_edition = lib
            .and_then(|l| l.get("edition"))
            .and_then(toml::Value::as_str)
            .map_or_else(|| edition.clone(), str::to_owned);
        targets.push(json!({
            "name": lib_name(m),
            "kind": kinds,
            "crate_types": crate_types,
            "edition": lib_edition,
            "src_path": normalize(&path).display().to_string(),
        }));
    }
    targets.extend(bin_targets(m, &edition));
    let build = package_value(&m.table, ws, "build");
    let script = match build {
        Some(toml::Value::Boolean(false)) => None,
        Some(toml::Value::String(p)) => Some(m.dir.join(p)),
        _ => Some(m.dir.join("build.rs")).filter(|p| p.exists()),
    };
    if let Some(path) = script {
        targets.push(json!({
            "name": "build-script-build",
            "kind": ["custom-build"],
            "crate_types": ["bin"],
            "edition": edition,
            "src_path": normalize(&path).display().to_string(),
        }));
    }
    let mut features: BTreeMap<String, Vec<String>> = m
        .table
        .get("features")
        .and_then(toml::Value::as_table)
        .map(|t| {
            t.iter()
                .map(|(k, v)| {
                    let list = v
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(toml::Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    (k.clone(), list)
                })
                .collect()
        })
        .unwrap_or_default();
    // Une dépendance optionnelle jamais nommée par `dep:` est une
    // fonctionnalité implicite ; cargo l'écrit.
    for d in m.deps.iter().filter(|d| d.optional) {
        let local = d.rename.clone().unwrap_or_else(|| d.package.clone());
        let explicit = format!("dep:{local}");
        if !features.values().flatten().any(|e| *e == explicit) {
            features.entry(local).or_insert_with(|| vec![explicit]);
        }
    }
    let deps: Vec<Value> = m
        .deps
        .iter()
        .map(|d| {
            json!({
                "name": d.package,
                "rename": d.rename,
                "kind": d.kind,
                "optional": d.optional,
                "uses_default_features": d.default_features,
                "features": d.features,
                "target": d.target,
            })
        })
        .collect();
    let readme = s("readme").or_else(|| {
        ["README.md", "README.txt", "README"]
            .into_iter()
            .find(|f| m.dir.join(f).exists())
            .map(str::to_owned)
    });
    let authors: Vec<String> = package_value(&m.table, ws, "authors")
        .and_then(|v| {
            v.as_array().map(|a| {
                a.iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
        })
        .unwrap_or_default();
    Ok(json!({
        "id": m.id,
        "name": m.name,
        "version": m.version,
        "source": m.source,
        "manifest_path": m.dir.join("Cargo.toml").display().to_string(),
        "targets": targets,
        "features": features,
        "dependencies": deps,
        "links": s("links"),
        "authors": authors,
        "description": s("description"),
        "homepage": s("homepage"),
        "license": s("license"),
        "license_file": s("license-file"),
        "readme": readme,
        "repository": s("repository"),
        "rust_version": s("rust-version"),
    }))
}
