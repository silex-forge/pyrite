//! Le plan : les paquets d'un espace de travail et leurs liens, tels que
//! `cargo metadata --format-version 1 --all-features --filter-platform
//! <cible>` les écrit sur l'hôte (le verrou `Cargo.lock` déjà appliqué).
//!
//! Le plan garde les chemins de la machine où il a été fait ; tout ce qui
//! est sous la racine de l'espace de travail est rapporté à la racine
//! donnée au chargement (sous Silex : `/src`), `vendor/` compris (sources
//! remplacées par `cargo vendor`). Un paquet hors de la racine (registre de
//! l'hôte) garde son chemin et n'est pas construit (voir
//! [`Package::outside`]).
//!
//! La résolution des fonctionnalités de `cargo metadata` n'est pas
//! reprise : elle unifie celles des dépendances de développement
//! (voir [`crate::features`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Genre d'une dépendance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

impl DepKind {
    fn parse(v: &Value) -> Result<Self, String> {
        match v.as_str() {
            None => Ok(Self::Normal),
            Some("dev") => Ok(Self::Dev),
            Some("build") => Ok(Self::Build),
            Some(other) => Err(format!("unknown dependency kind `{other}`")),
        }
    }
}

/// Une dépendance déclarée dans un `Cargo.toml`.
#[derive(Clone, Debug)]
pub struct Declared {
    /// Nom du paquet visé.
    pub package: String,
    /// Nom local (`bee = { package = "essai-b" }`), sinon celui du paquet.
    pub local: String,
    pub kind: DepKind,
    pub optional: bool,
    pub default_features: bool,
    pub features: Vec<String>,
    /// Condition de plateforme (`cfg(…)` ou triplet), telle qu'écrite.
    pub platform: Option<String>,
}

/// Une cible de construction d'un paquet (`lib`, `bin`, `custom-build`…).
#[derive(Clone, Debug)]
pub struct Target {
    pub name: String,
    pub kinds: Vec<String>,
    pub crate_types: Vec<String>,
    pub edition: String,
    /// Source racine, rapportée à la racine de l'espace de travail.
    pub src: PathBuf,
}

/// Un paquet du plan.
#[derive(Clone, Debug)]
pub struct Package {
    pub id: String,
    /// L'identifiant sans la racine où le plan a été fait
    /// (`path+file://./lib/cap#…`) : les empreintes de nommage en viennent,
    /// et ne dépendent ni de la machine ni du dossier.
    pub key: String,
    pub name: String,
    /// Dossier du paquet, rapporté à la racine de l'espace de travail.
    pub dir: PathBuf,
    pub targets: Vec<Target>,
    pub features: BTreeMap<String, Vec<String>>,
    pub declared: Vec<Declared>,
    /// Membre de l'espace de travail.
    pub member: bool,
    /// Hors de la racine de l'espace de travail (registre de l'hôte) :
    /// chemins laissés tels quels, construction refusée.
    pub outside: bool,
    /// Venu d'un registre (`vendor/` compris) : ses lints sont plafonnés
    /// (`--cap-lints allow`), comme cargo.
    pub registry: bool,
    pub version: String,
    /// Ce que cargo donne à `rustc` dans `CARGO_PKG_*` : (suffixe, valeur).
    pub metadata: Vec<(&'static str, String)>,
    /// Clé `links` du manifeste.
    pub links: Option<String>,
}

impl Package {
    /// La bibliothèque du paquet, s'il en a une.
    #[must_use]
    pub fn lib(&self) -> Option<&Target> {
        self.targets.iter().find(|t| {
            t.kinds
                .iter()
                .any(|k| matches!(k.as_str(), "lib" | "rlib" | "proc-macro"))
        })
    }

    /// Les exécutables du paquet (`[[bin]]`, `src/main.rs`).
    pub fn bins(&self) -> impl Iterator<Item = &Target> {
        self.targets
            .iter()
            .filter(|t| t.kinds.iter().any(|k| k == "bin"))
    }

    /// Le script de construction (`build.rs`) du paquet, s'il en a un.
    #[must_use]
    pub fn build_script(&self) -> Option<&Target> {
        self.targets
            .iter()
            .find(|t| t.kinds.iter().any(|k| k == "custom-build"))
    }
}

/// Un lien résolu : le paquet visé, son nom d'`--extern`, et les genres et
/// plateformes sous lesquels il vaut.
#[derive(Clone, Debug)]
pub struct Edge {
    pub to: String,
    pub extern_name: String,
    pub kinds: Vec<(DepKind, Option<String>)>,
}

/// Le plan d'un espace de travail.
#[derive(Debug)]
pub struct Plan {
    pub root: PathBuf,
    pub packages: BTreeMap<String, Package>,
    pub edges: BTreeMap<String, Vec<Edge>>,
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a Value, String> {
    v.get(key).ok_or_else(|| format!("plan: missing `{key}`"))
}

fn string(v: &Value, key: &str) -> Result<String, String> {
    field(v, key)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("plan: `{key}` is not a string"))
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a [Value], String> {
    field(v, key)?
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("plan: `{key}` is not an array"))
}

fn strings(v: &Value, key: &str) -> Result<Vec<String>, String> {
    array(v, key)?
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("plan: `{key}` holds a non-string"))
        })
        .collect()
}

impl Plan {
    /// Lit le plan `json` ; `root` remplace la racine qui y est écrite.
    ///
    /// # Errors
    ///
    /// Plan mal formé, paquet hors de l'espace de travail, plan sans
    /// résolution.
    pub fn parse(json: &str, root: &Path) -> Result<Self, String> {
        let v: Value = serde_json::from_str(json).map_err(|e| format!("plan: {e}"))?;
        let old_root = PathBuf::from(string(&v, "workspace_root")?);
        let members = strings(&v, "workspace_members")?;
        let relative = |p: &str| -> PathBuf {
            Path::new(p)
                .strip_prefix(&old_root)
                .map_or_else(|_| PathBuf::from(p), Path::to_path_buf)
        };
        let mut packages = BTreeMap::new();
        for p in array(&v, "packages")? {
            let id = string(p, "id")?;
            let manifest_path = string(p, "manifest_path")?;
            let outside = !Path::new(&manifest_path).starts_with(&old_root);
            let manifest = relative(&manifest_path);
            let dir = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut targets = Vec::new();
            for t in array(p, "targets")? {
                targets.push(Target {
                    name: string(t, "name")?,
                    kinds: strings(t, "kind")?,
                    crate_types: strings(t, "crate_types")?,
                    edition: string(t, "edition")?,
                    src: relative(&string(t, "src_path")?),
                });
            }
            let mut features = BTreeMap::new();
            if let Some(map) = field(p, "features")?.as_object() {
                for (name, list) in map {
                    let list = list
                        .as_array()
                        .ok_or("plan: feature list is not an array")?
                        .iter()
                        .filter_map(|s| s.as_str().map(str::to_owned))
                        .collect();
                    features.insert(name.clone(), list);
                }
            }
            let mut declared = Vec::new();
            for d in array(p, "dependencies")? {
                let package = string(d, "name")?;
                let local = d
                    .get("rename")
                    .and_then(Value::as_str)
                    .map_or_else(|| package.clone(), str::to_owned);
                declared.push(Declared {
                    local,
                    package,
                    kind: DepKind::parse(field(d, "kind")?)?,
                    optional: field(d, "optional")?.as_bool().unwrap_or(false),
                    default_features: field(d, "uses_default_features")?.as_bool().unwrap_or(true),
                    features: strings(d, "features")?,
                    platform: d.get("target").and_then(Value::as_str).map(str::to_owned),
                });
            }
            let member = members.contains(&id);
            let name = string(p, "name")?;
            let version = string(p, "version")?;
            let text = |key: &str| p.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
            let authors = p
                .get("authors")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(":")
                })
                .unwrap_or_default();
            let metadata = vec![
                ("AUTHORS", authors),
                ("DESCRIPTION", text("description")),
                ("HOMEPAGE", text("homepage")),
                ("LICENSE", text("license")),
                ("LICENSE_FILE", text("license_file")),
                ("NAME", name.clone()),
                ("README", text("readme")),
                ("REPOSITORY", text("repository")),
                ("RUST_VERSION", text("rust_version")),
                ("VERSION", version.clone()),
            ];
            let registry = p
                .get("source")
                .and_then(Value::as_str)
                .is_some_and(|s| s.starts_with("registry+") || s.starts_with("sparse+"));
            let key = id.replacen(
                &format!("path+file://{}", old_root.display()),
                "path+file://.",
                1,
            );
            packages.insert(
                id.clone(),
                Package {
                    name,
                    key,
                    id,
                    dir,
                    targets,
                    features,
                    declared,
                    member,
                    outside,
                    registry,
                    version,
                    metadata,
                    links: p.get("links").and_then(Value::as_str).map(str::to_owned),
                },
            );
        }
        let resolve = field(&v, "resolve")?;
        if resolve.is_null() {
            return Err("plan: no resolution (made with --no-deps?)".into());
        }
        let mut edges = BTreeMap::new();
        for node in array(resolve, "nodes")? {
            let mut list = Vec::new();
            for d in array(node, "deps")? {
                let mut kinds = Vec::new();
                for k in array(d, "dep_kinds")? {
                    kinds.push((
                        DepKind::parse(field(k, "kind")?)?,
                        k.get("target").and_then(Value::as_str).map(str::to_owned),
                    ));
                }
                list.push(Edge {
                    to: string(d, "pkg")?,
                    extern_name: string(d, "name")?,
                    kinds,
                });
            }
            edges.insert(string(node, "id")?, list);
        }
        Ok(Self {
            root: root.to_path_buf(),
            packages,
            edges,
        })
    }

    /// Le paquet nommé `name` (un seul de ce nom dans le plan).
    ///
    /// # Errors
    ///
    /// Aucun paquet de ce nom, ou plusieurs.
    pub fn by_name(&self, name: &str) -> Result<&Package, String> {
        let mut found = self.packages.values().filter(|p| p.name == name);
        match (found.next(), found.next()) {
            (Some(p), None) => Ok(p),
            (None, _) => Err(format!("no package `{name}` in the plan")),
            (Some(_), Some(_)) => Err(format!("several packages named `{name}`")),
        }
    }

    /// Le lien de `from` qui répond à la déclaration `d`, s'il est dans le
    /// plan (une dépendance d'une autre plateforme n'y est pas).
    #[must_use]
    pub fn edge_for(&self, from: &str, d: &Declared) -> Option<&Edge> {
        self.edges.get(from)?.iter().find(|e| {
            self.packages
                .get(&e.to)
                .is_some_and(|p| p.name == d.package)
                && e.kinds.contains(&(d.kind, d.platform.clone()))
                && (d.local == d.package || e.extern_name == d.local.replace('-', "_"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = r#"{
      "workspace_root": "/h/ws",
      "workspace_members": ["a#0.1.0"],
      "packages": [
        {"id": "a#0.1.0", "name": "a", "version": "0.1.0", "manifest_path": "/h/ws/a/Cargo.toml",
         "targets": [{"name": "a", "kind": ["lib"], "crate_types": ["lib"],
                      "edition": "2024", "src_path": "/h/ws/a/src/lib.rs"}],
         "features": {"default": ["x"], "x": []},
         "dependencies": [{"name": "b", "rename": "bee", "kind": null, "optional": false,
                           "uses_default_features": false, "features": ["f"], "target": null}]},
        {"id": "b#0.1.0", "name": "b", "version": "0.1.0", "manifest_path": "/h/ws/b/Cargo.toml",
         "targets": [{"name": "b", "kind": ["lib"], "crate_types": ["lib"],
                      "edition": "2021", "src_path": "/h/ws/b/src/lib.rs"},
                     {"name": "build-script-build", "kind": ["custom-build"],
                      "crate_types": ["bin"], "edition": "2021", "src_path": "/h/ws/b/build.rs"}],
         "features": {}, "dependencies": []}
      ],
      "resolve": {"nodes": [
        {"id": "a#0.1.0", "deps": [{"name": "bee", "pkg": "b#0.1.0",
                                    "dep_kinds": [{"kind": null, "target": null}]}]},
        {"id": "b#0.1.0", "deps": []}
      ]}
    }"#;

    #[test]
    fn lecture() {
        let plan = Plan::parse(PLAN, Path::new("/src")).unwrap();
        let a = plan.by_name("a").unwrap();
        assert!(a.member);
        assert_eq!(a.dir, Path::new("a"));
        assert_eq!(a.lib().unwrap().src, Path::new("a/src/lib.rs"));
        let d = &a.declared[0];
        assert_eq!((d.package.as_str(), d.local.as_str()), ("b", "bee"));
        assert!(!d.default_features);
        assert_eq!(plan.edge_for(&a.id, d).unwrap().to, "b#0.1.0");
        let b = plan.by_name("b").unwrap();
        assert!(!b.member && b.build_script().is_some());
        assert_eq!(a.version, "0.1.0");
        // La clé des empreintes ne garde rien de la racine de l'hôte.
        assert!(!a.key.contains("/h/ws"), "{}", a.key);
    }

    #[test]
    fn refus() {
        let outside = PLAN.replace("/h/ws/b/", "/h/registry/b/");
        let plan = Plan::parse(&outside, Path::new("/src")).unwrap();
        let b = plan.by_name("b").unwrap();
        assert!(b.outside && b.dir == Path::new("/h/registry/b"));
        let unresolved = PLAN.replace(r#""resolve": {"#, r#""resolve": null, "x": {"#);
        assert!(Plan::parse(&unresolved, Path::new("/src")).is_err());
        assert!(Plan::parse("{", Path::new("/src")).is_err());
        let plan = Plan::parse(PLAN, Path::new("/src")).unwrap();
        assert!(plan.by_name("z").is_err());
    }
}
