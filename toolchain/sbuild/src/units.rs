//! Le graphe des unités : par paquet activé et par contexte (cible ou
//! hôte), sa bibliothèque ; pour un paquet qui a un `build.rs`, la
//! construction du script (un exécutable de l'hôte) et son lancement. Les
//! lignes de commande de `rustc` sont, argument pour argument, celles de
//! `cargo build -v` (aux empreintes de nommage près, et sans
//! `--error-format=json`) ; ce qu'un script écrit (`cargo::rustc-cfg`…)
//! s'y ajoute au lancement (voir [`crate::script`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use onyx_crypto::digest::Sha256Stream;

use crate::features::{Activation, Ctx, Key, dep_ctx};
use crate::manifest::{self, Profile};
use crate::plan::{DepKind, Package, Plan};

/// Ce que fait une unité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Une bibliothèque (`rlib`).
    Lib,
    /// Le script de construction d'un paquet, compilé pour l'hôte.
    ScriptBuild,
    /// Le lancement de ce script ; sa sortie règle la bibliothèque.
    ScriptRun,
    /// Les essais de la bibliothèque (`--test`), un exécutable.
    Test,
    /// Un exécutable du paquet (`[[bin]]`, `src/main.rs`).
    Bin,
}

/// Ce que `rustc` produit pour une unité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Lib,
    Bin,
    Test,
}

/// Une unité de construction.
#[derive(Debug, Clone)]
pub struct Unit {
    pub kind: Kind,
    pub ctx: Ctx,
    /// Nom du paquet.
    pub package: String,
    /// Identifiant du paquet dans le plan.
    pub id: String,
    pub crate_name: String,
    /// Empreinte de nommage (`-C metadata`, `-C extra-filename`).
    pub hash: String,
    /// Unités dont elle dépend (indices), avec leur nom d'`--extern`
    /// (vide pour l'ordre seul : script avant bibliothèque).
    pub deps: Vec<(usize, String)>,
    /// Bibliothèque : le lancement de son script ; lancement : la
    /// construction du script.
    pub script: Option<usize>,
    /// Arguments de `rustc`, lancé depuis la racine de l'espace de
    /// travail (vide pour un lancement de script).
    pub args: Vec<String>,
    /// Variables d'environnement de `rustc` ou du script.
    pub env: Vec<(String, String)>,
    /// `--out-dir` de `rustc` ; pour un lancement, `OUT_DIR`.
    pub out_dir: PathBuf,
    /// Dossier du paquet, rapporté à la racine.
    pub manifest_dir: PathBuf,
    /// Clé `links` du paquet (`DEP_<links>_*` des scripts dépendants).
    pub links: Option<String>,
    /// Exécutable : la copie sous son nom, dans le dossier du profil
    /// (comme cargo, `target/<cible>/release/<nom>`).
    pub uplift: Option<PathBuf>,
}

impl Unit {
    /// La bibliothèque produite.
    #[must_use]
    pub fn rlib(&self) -> PathBuf {
        self.out_dir
            .join(format!("lib{}-{}.rlib", self.crate_name, self.hash))
    }

    /// Les métadonnées produites, que les dépendants lisent.
    #[must_use]
    pub fn rmeta(&self) -> PathBuf {
        self.out_dir
            .join(format!("lib{}-{}.rmeta", self.crate_name, self.hash))
    }

    /// L'exécutable d'un script de construction.
    #[must_use]
    pub fn executable(&self) -> PathBuf {
        self.out_dir
            .join(format!("{}-{}", self.crate_name, self.hash))
    }

    /// Le nom de sa marque d'empreinte, unique dans le dossier de
    /// construction.
    #[must_use]
    pub fn mark_name(&self) -> String {
        match self.kind {
            Kind::Lib => format!("{}-{}", self.crate_name, self.hash),
            Kind::ScriptBuild => format!("build-{}-{}", self.package, self.hash),
            Kind::ScriptRun => format!("run-{}-{}", self.package, self.hash),
            Kind::Test => format!("test-{}-{}", self.crate_name, self.hash),
            Kind::Bin => format!("bin-{}-{}", self.crate_name, self.hash),
        }
    }

    /// Le fichier des dépendances de sources écrit par `rustc`.
    #[must_use]
    pub fn dep_info(&self) -> PathBuf {
        self.out_dir
            .join(format!("{}-{}.d", self.crate_name, self.hash))
    }

    /// Ce que l'unité produit et qui doit exister pour qu'elle soit à jour.
    #[must_use]
    pub fn outputs(&self) -> Vec<PathBuf> {
        match self.kind {
            Kind::Lib => vec![self.rlib(), self.rmeta()],
            Kind::ScriptBuild | Kind::Test => vec![self.executable()],
            Kind::Bin => self
                .uplift
                .iter()
                .cloned()
                .chain([self.executable()])
                .collect(),
            Kind::ScriptRun => vec![self.out_dir.clone()],
        }
    }
}

/// Le graphe, dans un ordre où chaque unité suit ses dépendances.
#[derive(Debug)]
pub struct Graph {
    pub units: Vec<Unit>,
    /// `<target-dir>/<cible>/<profil>/deps`.
    pub deps_dir: PathBuf,
    /// `--target-dir`.
    pub target_dir: PathBuf,
}

/// Ce qui règle toutes les unités.
pub struct Settings<'a> {
    pub target: &'a str,
    pub target_dir: &'a Path,
    pub profile: &'a Profile,
    /// Options de `rustc` des unités de la cible (pas de l'hôte, comme
    /// cargo avec `--target`).
    pub rustflags: &'a [String],
    /// Paquets demandés (`CARGO_PRIMARY_PACKAGE`).
    pub primary: &'a [String],
    /// Construit aussi les essais des paquets demandés (`sbuild test`).
    pub test: bool,
    /// Éditeur de liens des unités de la cible (`-C linker`).
    pub target_linker: Option<&'a str>,
    /// Éditeur de liens des unités de l'hôte (scripts de construction).
    pub host_linker: Option<&'a str>,
}

pub(crate) fn short_hash(parts: &[&str]) -> String {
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

/// Le profil des unités de l'hôte (`build-override` par défaut de
/// cargo) : sans optimisation ni découpage réglé, déroulement des
/// paniques ; le reste comme le profil.
#[must_use]
pub fn host_profile(p: &Profile) -> Profile {
    Profile {
        opt_level: "0".into(),
        codegen_units: None,
        panic_abort: false,
        ..p.clone()
    }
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

/// Ce qui sert à construire un nœud : les liens activés d'un paquet dans
/// un contexte, (genre, nœud visé, nom d'`--extern`).
fn links(plan: &Plan, act: &Activation, key: &Key) -> Vec<(DepKind, Key, String)> {
    let pkg = &plan.packages[&key.1];
    let mut out: Vec<(DepKind, Key, String)> = act.deps[key]
        .iter()
        .filter_map(|&i| {
            let d = &pkg.declared[i];
            plan.edge_for(&key.1, d).map(|e| {
                (
                    d.kind,
                    (dep_ctx(key.0, d), e.to.clone()),
                    e.extern_name.clone(),
                )
            })
        })
        .collect();
    out.sort_by(|a, b| (a.0, &a.2).cmp(&(b.0, &b.2)));
    out.dedup();
    out
}

/// Les variables de `rustc` que cargo pose pour un paquet.
fn rustc_env(root: &Path, pkg: &Package, crate_name: &str, primary: bool) -> Vec<(String, String)> {
    let dir = root.join(&pkg.dir);
    let mut env: Vec<(String, String)> = vec![
        ("CARGO_CRATE_NAME".into(), crate_name.into()),
        ("CARGO_MANIFEST_DIR".into(), dir.display().to_string()),
        (
            "CARGO_MANIFEST_PATH".into(),
            dir.join("Cargo.toml").display().to_string(),
        ),
    ];
    for (k, v) in &pkg.metadata {
        env.push((format!("CARGO_PKG_{k}"), v.clone()));
    }
    let (core, pre) = pkg
        .version
        .split_once('-')
        .unwrap_or((pkg.version.as_str(), ""));
    let mut parts = core.splitn(3, '.');
    for k in ["MAJOR", "MINOR", "PATCH"] {
        env.push((
            format!("CARGO_PKG_VERSION_{k}"),
            parts.next().unwrap_or("").to_owned(),
        ));
    }
    env.push(("CARGO_PKG_VERSION_PRE".into(), pre.into()));
    if primary {
        env.push(("CARGO_PRIMARY_PACKAGE".into(), "1".into()));
    }
    env
}

struct Ctxs<'a> {
    plan: &'a Plan,
    s: &'a Settings<'a>,
    root_manifest: toml::Table,
    host_profile: Profile,
}

impl Ctxs<'_> {
    fn profile(&self, ctx: Ctx) -> &Profile {
        match ctx {
            Ctx::Target => self.s.profile,
            Ctx::Host => &self.host_profile,
        }
    }

    /// `<target-dir>[/<cible>]/<profil>` du contexte.
    fn profile_dir(&self, ctx: Ctx) -> PathBuf {
        match ctx {
            Ctx::Target => self
                .s
                .target_dir
                .join(self.s.target)
                .join(self.s.profile.dir),
            Ctx::Host => self.s.target_dir.join(self.s.profile.dir),
        }
    }

    fn host_deps(&self) -> PathBuf {
        self.profile_dir(Ctx::Host).join("deps")
    }

    /// Les arguments communs d'un `rustc` : de `--crate-name` à `-L`.
    #[allow(clippy::too_many_arguments)]
    fn base_args(
        &self,
        pkg: &Package,
        ctx: Ctx,
        crate_name: &str,
        edition: &str,
        src: &Path,
        mode: Mode,
        features: &[&String],
        hash: &str,
        out_dir: &Path,
    ) -> Result<Vec<String>, String> {
        // Les essais se déroulent toujours (comme cargo, `panic` ne vaut
        // pas pour eux).
        let test_profile;
        let profile = if mode == Mode::Test {
            test_profile = Profile {
                panic_abort: false,
                ..self.profile(ctx).clone()
            };
            &test_profile
        } else {
            self.profile(ctx)
        };
        // Comme cargo : les sources d'un registre (`vendor/`) par leur
        // chemin entier, celles de l'espace rapportées à la racine.
        let src = if pkg.registry {
            self.plan.root.join(src)
        } else {
            src.to_path_buf()
        };
        let mut args: Vec<String> = vec![
            "--crate-name".into(),
            crate_name.into(),
            format!("--edition={edition}"),
            src.display().to_string(),
        ];
        match mode {
            Mode::Bin => args.extend([
                "--crate-type".into(),
                "bin".into(),
                "--emit=dep-info,link".into(),
            ]),
            Mode::Lib => args.extend([
                "--crate-type".into(),
                "lib".into(),
                "--emit=dep-info,metadata,link".into(),
            ]),
            Mode::Test => args.push("--emit=dep-info,link".into()),
        }
        args.extend(profile_flags(profile));
        if !pkg.registry {
            let manifest_table = manifest::read(&self.plan.root.join(&pkg.dir).join("Cargo.toml"))?;
            args.extend(manifest::lint_flags(&manifest_table, &self.root_manifest)?);
        }
        args.extend(assertion_flags(profile));
        if mode == Mode::Test {
            args.push("--test".into());
        }
        for f in features {
            args.push("--cfg".into());
            args.push(format!("feature=\"{f}\""));
        }
        args.push("--check-cfg".into());
        args.push("cfg(docsrs,test)".into());
        let declared: Vec<String> = pkg
            .features
            .keys()
            .map(|f| format!("\"{f}\""))
            .chain(implicit_features(self.plan, &pkg.id).map(|f| format!("\"{f}\"")))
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
            out_dir.display().to_string(),
        ]);
        if ctx == Ctx::Target {
            args.extend(["--target".into(), self.s.target.into()]);
        }
        let linker = match ctx {
            Ctx::Target => self.s.target_linker,
            Ctx::Host => self.s.host_linker,
        };
        if let Some(linker) = linker {
            args.extend(["-C".into(), format!("linker={linker}")]);
        }
        if let Some(strip) = &profile.strip {
            args.extend(["-C".into(), format!("strip={strip}")]);
        }
        if profile.incremental && pkg.member {
            args.extend([
                "-C".into(),
                format!(
                    "incremental={}",
                    self.profile_dir(ctx).join("incremental").display()
                ),
            ]);
        }
        args.extend([
            "-L".into(),
            format!(
                "dependency={}",
                self.profile_dir(ctx).join("deps").display()
            ),
        ]);
        if ctx == Ctx::Target {
            args.extend([
                "-L".into(),
                format!("dependency={}", self.host_deps().display()),
            ]);
        }
        Ok(args)
    }
}

/// Construit le graphe des unités activées.
///
/// # Errors
///
/// Paquet sans bibliothèque, hors de la racine, macro procédurale (pas
/// encore), cycle, manifeste illisible.
pub fn graph(plan: &Plan, act: &Activation, s: &Settings<'_>) -> Result<Graph, String> {
    let c = Ctxs {
        plan,
        s,
        root_manifest: manifest::read(&plan.root.join("Cargo.toml"))?,
        host_profile: host_profile(s.profile),
    };

    // Ordre : dépendances d'abord, puis par clé (déterministe).
    let mut order: Vec<Key> = Vec::new();
    let mut state: BTreeMap<Key, bool> = BTreeMap::new();
    fn visit(
        plan: &Plan,
        act: &Activation,
        key: &Key,
        state: &mut BTreeMap<Key, bool>,
        order: &mut Vec<Key>,
    ) -> Result<(), String> {
        match state.get(key) {
            Some(true) => return Ok(()),
            Some(false) => return Err(format!("dependency cycle through `{}`", key.1)),
            None => {}
        }
        state.insert(key.clone(), false);
        // Les dépendances de développement viennent après (elles peuvent
        // dépendre du paquet lui-même) : seuls les essais en dépendent.
        for (_, to, _) in links(plan, act, key)
            .into_iter()
            .filter(|(k, _, _)| *k != DepKind::Dev)
        {
            visit(plan, act, &to, state, order)?;
        }
        state.insert(key.clone(), true);
        order.push(key.clone());
        Ok(())
    }
    for key in act.features.keys() {
        visit(plan, act, key, &mut state, &mut order)?;
    }

    let mut index: BTreeMap<Key, usize> = BTreeMap::new();
    let mut scripts: BTreeMap<Key, Option<usize>> = BTreeMap::new();
    let mut units: Vec<Unit> = Vec::new();
    for key in order {
        let (ctx, id) = (key.0, key.1.clone());
        let pkg = &plan.packages[&id];
        if pkg.outside {
            return Err(format!(
                "`{}` is outside the workspace and not vendored (cargo vendor)",
                pkg.name
            ));
        }
        let lib = pkg.lib();
        if let Some(lib) = lib
            && lib.crate_types.iter().any(|t| t != "lib" && t != "rlib")
        {
            return Err(format!(
                "`{}`: crate type {:?} not supported yet",
                pkg.name, lib.crate_types
            ));
        }
        let crate_name = lib.map_or(&pkg.name, |l| &l.name).replace('-', "_");
        let features: Vec<&String> = act.features[&key].iter().collect();
        let feature_list: Vec<&str> = features.iter().map(|f| f.as_str()).collect();
        let all = links(plan, act, &key);
        let normal: Vec<(usize, String)> = all
            .iter()
            .filter(|(k, _, _)| *k == DepKind::Normal)
            .map(|(_, to, name)| (index[to], name.clone()))
            .collect();
        let primary = ctx == Ctx::Target && s.primary.contains(&pkg.name);
        let env = rustc_env(&plan.root, pkg, &crate_name, primary);

        // Le script de construction : compilé (hôte), puis lancé.
        let mut script = None;
        if let Some(bs) = pkg.build_script() {
            let build_deps: Vec<(usize, String)> = all
                .iter()
                .filter(|(k, _, _)| *k == DepKind::Build)
                .map(|(_, to, name)| (index[to], name.clone()))
                .collect();
            let dep_hashes: Vec<&str> = build_deps
                .iter()
                .map(|(u, _)| units[*u].hash.as_str())
                .collect();
            let hash = short_hash(
                &[
                    &[pkg.key.as_str(), "build-script", s.profile.dir][..],
                    &feature_list,
                    &dep_hashes,
                ]
                .concat(),
            );
            let out_dir = c
                .profile_dir(Ctx::Host)
                .join("build")
                .join(format!("{}-{hash}", pkg.name));
            let mut args = c.base_args(
                pkg,
                Ctx::Host,
                "build_script_build",
                &bs.edition,
                &bs.src,
                Mode::Bin,
                &features,
                &hash,
                &out_dir,
            )?;
            for (u, name) in &build_deps {
                args.push("--extern".into());
                args.push(format!("{name}={}", units[*u].rlib().display()));
            }
            if pkg.registry {
                args.extend(["--cap-lints".into(), "allow".into()]);
            }
            let build = units.len();
            units.push(Unit {
                kind: Kind::ScriptBuild,
                ctx: Ctx::Host,
                package: pkg.name.clone(),
                id: id.clone(),
                crate_name: "build_script_build".into(),
                hash: hash.clone(),
                deps: build_deps,
                script: None,
                args,
                env: rustc_env(&plan.root, pkg, "build_script_build", false),
                out_dir,
                manifest_dir: pkg.dir.clone(),
                links: pkg.links.clone(),
                uplift: None,
            });
            let run_hash = short_hash(&[pkg.key.as_str(), "run", s.target, &hash]);
            let run_dir = c
                .profile_dir(ctx)
                .join("build")
                .join(format!("{}-{run_hash}", pkg.name))
                .join("out");
            // Les scripts des dépendances d'abord (`DEP_<links>_*`).
            let run_deps: Vec<(usize, String)> = normal
                .iter()
                .filter_map(|(u, _)| units[*u].script.map(|r| (r, String::new())))
                .collect();
            let run = units.len();
            units.push(Unit {
                kind: Kind::ScriptRun,
                ctx,
                package: pkg.name.clone(),
                id: id.clone(),
                crate_name: "build_script_build".into(),
                hash: run_hash,
                deps: run_deps,
                script: Some(build),
                args: Vec::new(),
                env: script_env(&c, pkg, ctx, &features, &run_dir),
                out_dir: run_dir,
                manifest_dir: pkg.dir.clone(),
                links: pkg.links.clone(),
                uplift: None,
            });
            script = Some(run);
        }
        scripts.insert(key.clone(), script);
        // Un paquet sans bibliothèque (un exécutable seul) : ses
        // exécutables, plus bas.
        let Some(lib) = lib else {
            continue;
        };

        let dep_hashes: Vec<&str> = normal
            .iter()
            .map(|(u, _)| units[*u].hash.as_str())
            .collect();
        let ctx_name = match ctx {
            Ctx::Target => s.target,
            Ctx::Host => "host",
        };
        let hash = short_hash(
            &[
                &[pkg.key.as_str(), ctx_name, s.profile.dir][..],
                &feature_list,
                &dep_hashes,
            ]
            .concat(),
        );
        let out_dir = c.profile_dir(ctx).join("deps");
        let mut args = c.base_args(
            pkg,
            ctx,
            &crate_name,
            &lib.edition,
            &lib.src,
            Mode::Lib,
            &features,
            &hash,
            &out_dir,
        )?;
        for (u, name) in &normal {
            args.push("--extern".into());
            args.push(format!("{name}={}", units[*u].rmeta().display()));
        }
        if pkg.registry {
            args.extend(["--cap-lints".into(), "allow".into()]);
        }
        if ctx == Ctx::Target {
            args.extend(s.rustflags.iter().cloned());
        }
        let mut deps = normal;
        if let Some(run) = script {
            deps.push((run, String::new()));
        }
        index.insert(key.clone(), units.len());
        units.push(Unit {
            kind: Kind::Lib,
            ctx,
            package: pkg.name.clone(),
            id: id.clone(),
            crate_name,
            hash,
            deps,
            script,
            args,
            env,
            out_dir,
            manifest_dir: pkg.dir.clone(),
            links: pkg.links.clone(),
            uplift: None,
        });
    }

    // Les exécutables des paquets demandés (cargo ne construit que les
    // leurs), avec la bibliothèque du paquet s'il en a une.
    let primaries: Vec<Key> = act
        .features
        .keys()
        .filter(|k| k.0 == Ctx::Target && s.primary.contains(&plan.packages[&k.1].name))
        .cloned()
        .collect();
    for key in &primaries {
        let pkg = &plan.packages[&key.1];
        for bin in pkg.bins() {
            let crate_name = bin.name.replace('-', "_");
            let features: Vec<&String> = act.features[key].iter().collect();
            let feature_list: Vec<&str> = features.iter().map(|f| f.as_str()).collect();
            let mut deps: Vec<(usize, String)> = links(plan, act, key)
                .iter()
                .filter(|(k, _, _)| *k == DepKind::Normal)
                .map(|(_, to, name)| (index[to], name.clone()))
                .collect();
            if let Some(&own) = index.get(key) {
                deps.push((own, units[own].crate_name.clone()));
            }
            deps.sort_by(|a, b| a.1.cmp(&b.1));
            let dep_hashes: Vec<&str> = deps.iter().map(|(u, _)| units[*u].hash.as_str()).collect();
            let hash = short_hash(
                &[
                    &[pkg.key.as_str(), "bin", &bin.name, s.target, s.profile.dir][..],
                    &feature_list,
                    &dep_hashes,
                ]
                .concat(),
            );
            let profile_dir = c.profile_dir(Ctx::Target);
            let out_dir = profile_dir.join("deps");
            let mut args = c.base_args(
                pkg,
                Ctx::Target,
                &crate_name,
                &bin.edition,
                &bin.src,
                Mode::Bin,
                &features,
                &hash,
                &out_dir,
            )?;
            for (u, name) in &deps {
                args.push("--extern".into());
                args.push(format!("{name}={}", units[*u].rlib().display()));
            }
            if pkg.registry {
                args.extend(["--cap-lints".into(), "allow".into()]);
            }
            args.extend(s.rustflags.iter().cloned());
            let script = scripts.get(key).copied().flatten();
            if let Some(run) = script {
                deps.push((run, String::new()));
            }
            let mut env = rustc_env(&plan.root, pkg, &crate_name, true);
            env.push(("CARGO_BIN_NAME".into(), bin.name.clone()));
            units.push(Unit {
                kind: Kind::Bin,
                ctx: Ctx::Target,
                package: pkg.name.clone(),
                id: pkg.id.clone(),
                crate_name,
                hash,
                deps,
                script,
                args,
                env,
                out_dir,
                manifest_dir: pkg.dir.clone(),
                links: pkg.links.clone(),
                uplift: Some(profile_dir.join(&bin.name)),
            });
        }
    }

    // Les essais des paquets demandés, après tout le reste.
    if s.test {
        let keys: Vec<Key> = act
            .features
            .keys()
            .filter(|k| k.0 == Ctx::Target && s.primary.contains(&plan.packages[&k.1].name))
            .cloned()
            .collect();
        for key in keys {
            let pkg = &plan.packages[&key.1];
            // Seules les bibliothèques ont des essais ici.
            let Some(&lib_unit) = index.get(&key) else {
                continue;
            };
            let (crate_name, script) = (units[lib_unit].crate_name.clone(), units[lib_unit].script);
            let lib = pkg
                .lib()
                .ok_or_else(|| format!("`{}` has no library", pkg.name))?;
            let features: Vec<&String> = act.features[&key].iter().collect();
            let feature_list: Vec<&str> = features.iter().map(|f| f.as_str()).collect();
            let mut deps: Vec<(usize, String)> = links(plan, act, &key)
                .iter()
                .filter(|(k, _, _)| matches!(k, DepKind::Normal | DepKind::Dev))
                .map(|(_, to, name)| (index[to], name.clone()))
                .collect();
            deps.sort_by(|a, b| a.1.cmp(&b.1));
            deps.dedup();
            let dep_hashes: Vec<&str> = deps.iter().map(|(u, _)| units[*u].hash.as_str()).collect();
            let hash = short_hash(
                &[
                    &[pkg.key.as_str(), "test", s.target, s.profile.dir][..],
                    &feature_list,
                    &dep_hashes,
                ]
                .concat(),
            );
            let out_dir = c.profile_dir(Ctx::Target).join("deps");
            let mut args = c.base_args(
                pkg,
                Ctx::Target,
                &crate_name,
                &lib.edition,
                &lib.src,
                Mode::Test,
                &features,
                &hash,
                &out_dir,
            )?;
            for (u, name) in &deps {
                args.push("--extern".into());
                args.push(format!("{name}={}", units[*u].rlib().display()));
            }
            if pkg.registry {
                args.extend(["--cap-lints".into(), "allow".into()]);
            }
            args.extend(s.rustflags.iter().cloned());
            if let Some(run) = script {
                deps.push((run, String::new()));
            }
            units.push(Unit {
                kind: Kind::Test,
                ctx: Ctx::Target,
                package: pkg.name.clone(),
                id: pkg.id.clone(),
                crate_name: crate_name.clone(),
                hash,
                deps,
                script,
                args,
                env: rustc_env(&plan.root, pkg, &crate_name, true),
                out_dir,
                manifest_dir: pkg.dir.clone(),
                links: pkg.links.clone(),
                uplift: None,
            });
        }
    }
    Ok(Graph {
        units,
        deps_dir: c.profile_dir(Ctx::Target).join("deps"),
        target_dir: s.target_dir.to_path_buf(),
    })
}

/// L'environnement d'un script de construction, comme cargo le donne
/// (sans ce qui dépend de la machine : `RUSTC`, `HOST`, `NUM_JOBS`,
/// `CARGO_CFG_*`, ajoutés au lancement).
fn script_env(
    c: &Ctxs<'_>,
    pkg: &Package,
    ctx: Ctx,
    features: &[&String],
    out_dir: &Path,
) -> Vec<(String, String)> {
    let profile = c.profile(ctx);
    let mut env = rustc_env(&c.plan.root, pkg, "build_script_build", false);
    env.retain(|(k, _)| k != "CARGO_CRATE_NAME");
    for f in features {
        env.push((
            format!("CARGO_FEATURE_{}", f.to_uppercase().replace('-', "_")),
            "1".into(),
        ));
    }
    if let Some(l) = &pkg.links {
        env.push(("CARGO_MANIFEST_LINKS".into(), l.clone()));
    }
    let target = match ctx {
        Ctx::Target => c.s.target.to_owned(),
        Ctx::Host => String::new(),
    };
    env.extend([
        (
            "OUT_DIR".into(),
            c.plan.root.join(out_dir).display().to_string(),
        ),
        ("TARGET".into(), target),
        ("OPT_LEVEL".into(), profile.opt_level.clone()),
        ("DEBUG".into(), profile.debuginfo.is_some().to_string()),
        ("PROFILE".into(), c.s.profile.dir.to_owned()),
    ]);
    if ctx == Ctx::Target {
        env.push(("CARGO_ENCODED_RUSTFLAGS".into(), c.s.rustflags.join("\x1f")));
    } else {
        env.push(("CARGO_ENCODED_RUSTFLAGS".into(), String::new()));
    }
    env
}

/// Les dépendances optionnelles qui sont des fonctionnalités implicites.
fn implicit_features<'a>(plan: &'a Plan, id: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    let pkg = &plan.packages[id];
    pkg.declared
        .iter()
        .filter(|d| d.optional && d.kind != DepKind::Dev)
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

    #[test]
    fn profil_de_l_hote() {
        let release = Profile {
            dir: "release",
            opt_level: "3".into(),
            debuginfo: Some("1".into()),
            debug_assertions: false,
            overflow_checks: true,
            panic_abort: true,
            codegen_units: Some(1),
            incremental: false,
            strip: None,
        };
        let host = host_profile(&release);
        assert_eq!(host.opt_level, "0");
        assert!(!host.panic_abort && host.codegen_units.is_none());
        assert_eq!(host.debuginfo.as_deref(), Some("1"));
        // `-C debug-assertions=off` (rustc les met à opt-level 0), et les
        // dépassements vérifiés comme le profil.
        assert_eq!(
            assertion_flags(&host),
            ["-C", "debug-assertions=off", "-C", "overflow-checks=on"]
        );
    }
}
