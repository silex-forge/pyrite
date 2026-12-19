//! La construction : chaque unité est refaite si son empreinte a changé,
//! jusqu'à `jobs` à la fois, chacune dès que ses dépendances sont faites.
//! L'empreinte est faite du contenu, pas des dates :
//!
//! - bibliothèque ou script compilé : la version de `rustc`, ses arguments
//!   et son environnement (ce que le script a dit compris), le contenu de
//!   chaque source que `rustc` a lue (son fichier `.d`), les empreintes
//!   des dépendances ;
//! - script lancé : l'empreinte de l'exécutable, son environnement, et le
//!   contenu de ce que sa dernière sortie nomme par `rerun-if-changed`
//!   (sans cela, de tout le dossier du paquet) et la valeur des variables
//!   de `rerun-if-env-changed`.
//!
//! Elle est gardée dans `<target-dir>/.sbuild/`, écrite seulement après un
//! succès. Un seul `sbuild` à la fois par dossier de construction : un
//! verrou, fichier créé exclusivement (voir [`Lock`]).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use onyx_crypto::digest::Sha256Stream;

use crate::features::Ctx;
use crate::memory;
use crate::script::{self, Output};
use crate::units::{Graph, Kind, Unit};

/// Les sources d'un fichier de dépendances de `rustc` (format Make :
/// `cible: source source…`, espaces échappées par `\`).
#[must_use]
pub fn dep_info_sources(text: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            continue;
        }
        let Some((_, rest)) = line.split_once(": ") else {
            continue;
        };
        let mut word = String::new();
        let mut chars = rest.chars().peekable();
        let mut push = |w: &mut String| {
            if !w.is_empty() {
                let p = PathBuf::from(std::mem::take(w));
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        };
        while let Some(c) = chars.next() {
            match c {
                '\\' if chars.peek() == Some(&' ') => {
                    word.push(' ');
                    chars.next();
                }
                ' ' => push(&mut word),
                c => word.push(c),
            }
        }
        push(&mut word);
    }
    out
}

/// Ajoute à `h` le contenu du fichier `path`, ou de tous les fichiers du
/// dossier `path` (dans l'ordre des noms, sans `target`) ; `None` si un
/// fichier nommé manque.
fn hash_path(h: &mut Sha256Stream, path: &Path) -> Option<()> {
    h.update(path.as_os_str().as_encoded_bytes());
    h.update(&[0]);
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .ok()?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.file_name().is_some_and(|n| n != "target"))
            .collect();
        entries.sort();
        for e in entries {
            hash_path(h, &e)?;
        }
        return Some(());
    }
    let bytes = fs::read(path).ok()?;
    h.update(&(bytes.len() as u64).to_le_bytes());
    h.update(&bytes);
    Some(())
}

fn hex(h: Sha256Stream) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Empreinte d'une compilation, `None` si une source manque (à refaire).
fn fingerprint(
    root: &Path,
    rustc_version: &str,
    args: &[String],
    env: &[(String, String)],
    sources: &[PathBuf],
    deps: &[String],
) -> Option<String> {
    let mut h = Sha256Stream::new();
    h.update(rustc_version.as_bytes());
    for a in args {
        h.update(a.as_bytes());
        h.update(&[0]);
    }
    for (k, v) in env {
        h.update(k.as_bytes());
        h.update(b"=");
        h.update(v.as_bytes());
        h.update(&[0]);
    }
    for s in sources {
        let bytes = fs::read(root.join(s)).ok()?;
        h.update(s.as_os_str().as_encoded_bytes());
        h.update(&[0]);
        h.update(&(bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    for d in deps {
        h.update(d.as_bytes());
    }
    Some(hex(h))
}

/// Ce que fait une construction.
pub struct Build<'a> {
    pub root: &'a Path,
    pub rustc: &'a Path,
    /// Écrit chaque commande au lieu de la lancer.
    pub dry_run: bool,
    /// Écrit chaque commande lancée (`Running`), comme `cargo build -v`.
    pub verbose: bool,
    /// Unités construites à la fois, au moins 1.
    pub jobs: usize,
    pub target: &'a str,
    /// Options de `rustc` de la cible (pour `--print cfg`).
    pub rustflags: &'a [String],
    /// Ce que `rustc -vV` écrit ([`rustc_version`]).
    pub version: &'a str,
    /// Sous Silex, le quota de chaque `rustc` ou script (0 : celui par
    /// défaut de `std`).
    pub job_memory: u64,
    /// Sous Silex, celui que `rustc` donne à ses propres enfants (éditeur
    /// de liens, assembleur, macros), par `SILEX_CHILD_QUOTA`.
    pub link_memory: u64,
    /// Ce dont `sbuild` dispose en tout (`--memory`), s'il est borné.
    pub budget: Option<u64>,
    /// Ce que `sbuild` garde pour son image et ses piles (`--reserve`) ;
    /// son tas est compté à part ([`crate::memory`]).
    pub reserve: u64,
}

/// Début de l'erreur d'un lancement refusé faute de quota : l'ordonnanceur
/// remet l'unité à plus tard et lance moins d'unités à la fois.
pub const NO_QUOTA: &str = "quota.memory: no quota left to run ";

/// L'erreur d'un lancement de `what` ; un refus faute de quota commence
/// par [`NO_QUOTA`].
fn spawn_error(what: &Path, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::QuotaExceeded {
        format!("{NO_QUOTA}`{}`: {e}", what.display())
    } else {
        format!("cannot run `{}`: {e}", what.display())
    }
}

/// Borne la mémoire d'un enfant : sous Silex, son quota (`job`) et celui
/// de ses enfants (`link`) ; sur l'hôte, rien.
#[cfg(target_os = "silex")]
fn limit(cmd: &mut Command, job: u64, link: u64) {
    use std::os::silex::process::CommandExt;
    if job > 0 {
        cmd.quota(job).env("SILEX_CHILD_QUOTA", link.to_string());
    }
}

#[cfg(not(target_os = "silex"))]
fn limit(_cmd: &mut Command, _job: u64, _link: u64) {}

/// Bilan d'une construction : paquets refaits et paquets à jour, une
/// entrée par unité.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub built: Vec<String>,
    pub fresh: Vec<String>,
}

/// Ce que `rustc -vV` écrit ; `rustc` lancé sous le quota d'une unité
/// (`job` octets, sous Silex : sans quota, un enfant n'a que 16 Mio et le
/// chargeur refuse `rustc`).
///
/// # Errors
///
/// `rustc` introuvable ou en échec.
pub fn rustc_version(rustc: &Path, job: u64) -> Result<String, String> {
    rustc_output(rustc, &["-vV"], job)
}

/// Le triplet de l'hôte dans ce qu'écrit `rustc -vV`.
#[must_use]
pub fn host_of(version: &str) -> String {
    version
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap_or("")
        .to_owned()
}

/// Ce que `rustc args` écrit, lancé sous le quota `job` (0 : celui par
/// défaut).
///
/// # Errors
///
/// `rustc` introuvable ou en échec.
pub fn rustc_output(rustc: &Path, args: &[&str], job: u64) -> Result<String, String> {
    let mut cmd = Command::new(rustc);
    cmd.args(args);
    limit(&mut cmd, job, job / 4);
    let out = cmd.output().map_err(|e| spawn_error(rustc, &e))?;
    if !out.status.success() {
        return Err(format!(
            "`{} {}` failed: {}",
            rustc.display(),
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Un mot pour le shell, entre guillemets simples s'il le faut (comme
/// `cargo build -v`).
fn quote(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_=/,.+".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

/// La commande, comme `cargo build -v` l'écrit.
#[must_use]
pub fn command_line(program: &Path, args: &[String]) -> String {
    let mut line = quote(&program.display().to_string());
    for a in args {
        line.push(' ');
        line.push_str(&quote(a));
    }
    line
}

/// Le verrou d'un dossier de construction : `<target-dir>/.sbuild-lock`,
/// créé exclusivement (à défaut de `File::lock` sous Silex), retiré à la
/// fin. Un `sbuild` tué le laisse : le message dit de le retirer.
pub struct Lock {
    path: PathBuf,
}

impl Lock {
    /// Prend le verrou de `target_dir`.
    ///
    /// # Errors
    ///
    /// Un autre `sbuild` le tient, ou le dossier ne s'écrit pas.
    pub fn take(target_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(target_dir).map_err(|e| format!("{}: {e}", target_dir.display()))?;
        let path = target_dir.join(".sbuild-lock");
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write as _;
                let _ = writeln!(f, "{}", std::process::id());
                Ok(Self { path })
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(format!(
                "{} is locked by another sbuild ({}); remove that file if none runs",
                target_dir.display(),
                path.display()
            )),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Le nombre d'unités construites à la fois : `requested`, ramené à ce
/// que la mémoire `budget` permet une fois la réserve de `sbuild` ôtée,
/// chaque unité (un `rustc` ou un script) en prenant `per_job`. Sans
/// budget connu (l'hôte), `requested`.
///
/// # Errors
///
/// `quota.memory` : pas même une unité ne tient dans le budget.
pub fn jobs_for(
    requested: usize,
    budget: Option<u64>,
    per_job: u64,
    reserve: u64,
) -> Result<usize, String> {
    let requested = requested.max(1);
    let Some(budget) = budget else {
        return Ok(requested);
    };
    let left = budget.saturating_sub(reserve);
    let fit = left
        .checked_div(per_job)
        .map_or(requested, |n| usize::try_from(n).unwrap_or(usize::MAX));
    if fit == 0 {
        return Err(format!(
            "quota.memory: one job needs {per_job} bytes, {left} left of {budget} \
             after the {reserve} bytes kept for sbuild"
        ));
    }
    Ok(requested.min(fit))
}

/// Ce que les unités faites laissent à leurs dépendantes.
#[derive(Clone, Default)]
struct Done {
    print: String,
    /// Sortie d'un script lancé.
    output: Option<Output>,
    built: bool,
}

/// Ce qui ne change pas d'une unité à l'autre.
struct Context {
    version: String,
    host: String,
    cfg_target: Vec<(String, String)>,
    cfg_host: Vec<(String, String)>,
    marks: PathBuf,
}

/// Le fichier où la sortie d'un script lancé est gardée.
fn output_file(u: &Unit) -> PathBuf {
    u.out_dir.parent().unwrap_or(&u.out_dir).join("output")
}

impl Build<'_> {
    /// Construit `graph`.
    ///
    /// # Errors
    ///
    /// `rustc` introuvable ou en échec, script en échec, sorties
    /// impossibles à écrire.
    pub fn run(&self, graph: &Graph, out: &mut dyn std::io::Write) -> Result<Report, String> {
        let mut report = Report::default();
        if self.dry_run {
            for u in &graph.units {
                let line = match u.kind {
                    Kind::ScriptRun => command_line(&self.script_executable(graph, u), &[]),
                    _ => command_line(self.rustc, &u.args),
                };
                writeln!(out, "{line}").map_err(|e| e.to_string())?;
                report.built.push(u.package.clone());
            }
            return Ok(report);
        }
        let version = self.version.to_owned();
        let host = host_of(&version);
        let marks = graph.target_dir.join(".sbuild");
        fs::create_dir_all(&marks).map_err(|e| format!("{}: {e}", marks.display()))?;
        let needs_scripts = graph.units.iter().any(|u| u.kind == Kind::ScriptRun);
        let (cfg_target, cfg_host) = if needs_scripts {
            let mut target_args = vec!["--print", "cfg", "--target", self.target];
            target_args.extend(self.rustflags.iter().map(String::as_str));
            (
                script::cfg_env(&self.cached(&marks, &target_args)?),
                script::cfg_env(&self.cached(&marks, &["--print", "cfg"])?),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let cx = Context {
            version,
            host,
            cfg_target,
            cfg_host,
            marks,
        };

        let n = graph.units.len();
        let mut done: Vec<Option<Done>> = vec![None; n];
        let mut started = vec![false; n];
        let mut failure: Option<String> = None;
        let mut running = 0usize;
        // Unités à la fois : `-j`, puis ce que le quota porte encore,
        // `sbuild` compté ; `cap` baisse après un lancement refusé.
        let mut cap = self.jobs.max(1);
        let mut said = cap;
        let (tx, rx) = mpsc::channel::<(usize, Result<(Done, Vec<String>), String>)>();
        std::thread::scope(|scope| {
            loop {
                // Lance ce qui est prêt, tant qu'il y a de la place.
                if failure.is_none() {
                    let own = memory::own(self.reserve, memory::heap_in_use());
                    let allowed = cap.min(memory::fit(self.budget, own, self.job_memory));
                    if allowed < said && allowed > 0 {
                        said = allowed;
                        let _ = writeln!(
                            out,
                            "        Jobs reduced to {allowed} (sbuild uses {own} bytes of {})",
                            self.budget.unwrap_or(0)
                        );
                    }
                    if allowed == 0 && running == 0 {
                        failure = Some(format!(
                            "quota.memory: one job needs {} bytes, sbuild uses {own} of {}",
                            self.job_memory,
                            self.budget.unwrap_or(0)
                        ));
                    }
                    #[allow(clippy::needless_range_loop)]
                    for i in 0..n {
                        if running >= allowed || failure.is_some() {
                            break;
                        }
                        let ready = !started[i]
                            && graph.units[i].deps.iter().all(|(d, _)| done[*d].is_some())
                            && graph.units[i].script.is_none_or(|s| done[s].is_some());
                        if !ready {
                            continue;
                        }
                        started[i] = true;
                        running += 1;
                        let inputs: BTreeMap<usize, Done> = graph.units[i]
                            .deps
                            .iter()
                            .map(|(d, _)| *d)
                            .chain(graph.units[i].script)
                            .filter_map(|d| done[d].clone().map(|x| (d, x)))
                            .collect();
                        let tx = tx.clone();
                        let cx = &cx;
                        scope.spawn(move || {
                            let mut lines = Vec::new();
                            let r = self.unit(graph, cx, i, &inputs, &mut lines);
                            let _ = tx.send((i, r.map(|d| (d, lines))));
                        });
                    }
                }
                if running == 0 {
                    break;
                }
                let Ok((i, r)) = rx.recv() else { break };
                running -= 1;
                match r {
                    Ok((d, lines)) => {
                        for l in lines {
                            let _ = writeln!(out, "{l}");
                        }
                        let name = graph.units[i].package.clone();
                        if d.built {
                            report.built.push(name);
                        } else {
                            report.fresh.push(name);
                        }
                        done[i] = Some(d);
                    }
                    // Refusé faute de quota pendant que d'autres tournent :
                    // l'unité attend, et moins d'unités à la fois.
                    Err(e) if e.starts_with(NO_QUOTA) && running > 0 && failure.is_none() => {
                        started[i] = false;
                        cap = running;
                        if cap < said {
                            said = cap;
                            let _ = writeln!(
                                out,
                                "        Jobs reduced to {cap} (a launch was refused for lack of quota)"
                            );
                        }
                    }
                    Err(e) => {
                        failure.get_or_insert(e);
                    }
                }
            }
        });
        match failure {
            Some(e) => Err(e),
            None => Ok(report),
        }
    }

    /// Ce que `rustc` écrit pour `args`, gardé dans `marks` (selon sa
    /// version et `args`) : sous Silex, chaque lancement de `rustc` coûte
    /// sa lecture.
    fn cached(&self, marks: &Path, args: &[&str]) -> Result<String, String> {
        let mut h = Sha256Stream::new();
        h.update(self.version.as_bytes());
        for a in args {
            h.update(a.as_bytes());
            h.update(&[0]);
        }
        let file = marks.join(format!("rustc-{}", &hex(h)[..16]));
        if let Ok(text) = fs::read_to_string(&file) {
            return Ok(text);
        }
        let text = rustc_output(self.rustc, args, self.job_memory)?;
        fs::write(&file, &text).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(text)
    }

    /// Lance les essais construits (`sbuild test`), l'un après l'autre,
    /// depuis le dossier de leur paquet, avec `args` ; leur sortie va à
    /// celle de `sbuild`.
    ///
    /// # Errors
    ///
    /// Un exécutable d'essais introuvable ou en échec.
    pub fn run_tests(
        &self,
        graph: &Graph,
        args: &[String],
        out: &mut dyn std::io::Write,
    ) -> Result<usize, String> {
        let mut failed = Vec::new();
        let mut ran = 0;
        for u in graph.units.iter().filter(|u| u.kind == Kind::Test) {
            let exe = self.root.join(u.executable());
            writeln!(
                out,
                "     Running tests of {} ({})",
                u.package,
                exe.display()
            )
            .map_err(|e| e.to_string())?;
            let _ = out.flush();
            let mut cmd = Command::new(&exe);
            cmd.args(args)
                .current_dir(self.root.join(&u.manifest_dir))
                .envs(u.env.iter().map(|(k, v)| (k, v)));
            limit(&mut cmd, self.job_memory, self.link_memory);
            let status = cmd.status().map_err(|e| spawn_error(&exe, &e))?;
            ran += 1;
            if !status.success() {
                failed.push(format!("`{}` ({status})", u.package));
            }
        }
        if failed.is_empty() {
            Ok(ran)
        } else {
            Err(format!("tests failed: {}", failed.join(", ")))
        }
    }

    /// Où l'exécutable d'un script compilé est lancé.
    fn script_executable(&self, graph: &Graph, run: &Unit) -> PathBuf {
        let build = run.script.map(|b| &graph.units[b]);
        let exe = build.map_or_else(PathBuf::new, Unit::executable);
        if exe.is_absolute() {
            exe
        } else {
            self.root.join(exe)
        }
    }

    /// Fait (ou trouve à jour) l'unité `i` ; les lignes à écrire vont à
    /// `lines`.
    fn unit(
        &self,
        graph: &Graph,
        cx: &Context,
        i: usize,
        inputs: &BTreeMap<usize, Done>,
        lines: &mut Vec<String>,
    ) -> Result<Done, String> {
        let u = &graph.units[i];
        match u.kind {
            Kind::Lib | Kind::ScriptBuild | Kind::Test | Kind::Bin => {
                self.compile(graph, cx, u, inputs, lines)
            }
            Kind::ScriptRun => self.run_script(graph, cx, u, inputs, lines),
        }
    }

    fn compile(
        &self,
        graph: &Graph,
        cx: &Context,
        u: &Unit,
        inputs: &BTreeMap<usize, Done>,
        lines: &mut Vec<String>,
    ) -> Result<Done, String> {
        let mut args = u.args.clone();
        let mut env = u.env.clone();
        if let Some(run) = u
            .script
            .filter(|_| matches!(u.kind, Kind::Lib | Kind::Test | Kind::Bin))
        {
            let output = inputs
                .get(&run)
                .and_then(|d| d.output.clone())
                .unwrap_or_default();
            args.extend(output.rustc_args(
                matches!(u.kind, Kind::Test | Kind::Bin),
                u.kind == Kind::Bin,
            ));
            env.push((
                "OUT_DIR".into(),
                self.root
                    .join(&graph.units[run].out_dir)
                    .display()
                    .to_string(),
            ));
            env.extend(output.env.iter().cloned());
        }
        let deps: Vec<String> = u
            .deps
            .iter()
            .map(|(d, _)| d)
            .chain(u.script.iter())
            .filter_map(|d| inputs.get(d).map(|x| x.print.clone()))
            .collect();
        let mark = cx.marks.join(u.mark_name());
        let current = || {
            let text = fs::read_to_string(self.root.join(u.dep_info())).ok()?;
            fingerprint(
                self.root,
                &cx.version,
                &args,
                &env,
                &dep_info_sources(&text),
                &deps,
            )
        };
        let fresh = current().filter(|f| {
            fs::read_to_string(&mark).ok().as_deref() == Some(f.as_str())
                && u.outputs().iter().all(|p| self.root.join(p).exists())
        });
        if let Some(print) = fresh {
            lines.push(format!("       Fresh {}", u.package));
            return Ok(Done {
                print,
                output: None,
                built: false,
            });
        }
        lines.push(format!("   Compiling {}", u.package));
        if self.verbose {
            lines.push(format!(
                "     Running `{}`",
                command_line(self.rustc, &args)
            ));
        }
        // L'ancienne empreinte d'abord : une compilation interrompue
        // laisse l'unité à refaire.
        let _ = fs::remove_file(&mark);
        fs::create_dir_all(self.root.join(&u.out_dir))
            .map_err(|e| format!("{}: {e}", u.out_dir.display()))?;
        let mut cmd = Command::new(self.rustc);
        cmd.args(&args)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .current_dir(self.root);
        limit(&mut cmd, self.job_memory, self.link_memory);
        let status = cmd.status().map_err(|e| spawn_error(self.rustc, &e))?;
        if !status.success() {
            let what = match u.kind {
                Kind::ScriptBuild => "the build script of ",
                Kind::Test => "the tests of ",
                _ => "",
            };
            return Err(format!(
                "could not compile {what}`{}` ({status})",
                u.package
            ));
        }
        // Un exécutable aussi sous son nom, comme cargo.
        if let Some(uplift) = &u.uplift {
            let to = self.root.join(uplift);
            let _ = fs::remove_file(&to);
            fs::copy(self.root.join(u.executable()), &to)
                .map_err(|e| format!("{}: {e}", to.display()))?;
        }
        let print = current().ok_or_else(|| format!("`{}`: no dependency file", u.package))?;
        fs::write(&mark, &print).map_err(|e| format!("{}: {e}", mark.display()))?;
        Ok(Done {
            print,
            output: None,
            built: true,
        })
    }

    /// L'environnement d'un script lancé : celui du graphe, la
    /// configuration de sa cible, `RUSTC`, `HOST`, `NUM_JOBS` et les
    /// `DEP_<links>_<clé>` des scripts de ses dépendances.
    fn script_env(
        &self,
        graph: &Graph,
        cx: &Context,
        u: &Unit,
        inputs: &BTreeMap<usize, Done>,
    ) -> Vec<(String, String)> {
        let mut env = u.env.clone();
        for (k, v) in &mut env {
            if k == "TARGET" && v.is_empty() {
                v.clone_from(&cx.host);
            }
        }
        env.extend([
            ("HOST".into(), cx.host.clone()),
            ("RUSTC".into(), self.rustc.display().to_string()),
            ("NUM_JOBS".into(), self.jobs.to_string()),
            (
                "CARGO_MANIFEST_DIR".into(),
                self.root.join(&u.manifest_dir).display().to_string(),
            ),
        ]);
        env.extend(
            match u.ctx {
                Ctx::Target => &cx.cfg_target,
                Ctx::Host => &cx.cfg_host,
            }
            .iter()
            .cloned(),
        );
        for (d, _) in &u.deps {
            let dep = &graph.units[*d];
            let (Some(links), Some(output)) = (
                dep.links.as_ref(),
                inputs.get(d).and_then(|x| x.output.as_ref()),
            ) else {
                continue;
            };
            for (k, v) in &output.metadata {
                env.push((
                    format!(
                        "DEP_{}_{}",
                        links.to_uppercase().replace('-', "_"),
                        k.to_uppercase().replace('-', "_")
                    ),
                    v.clone(),
                ));
            }
        }
        env.sort();
        env.dedup_by(|a, b| a.0 == b.0);
        env
    }

    /// Empreinte d'un script lancé, d'après sa dernière sortie ; `None`
    /// si un fichier qu'elle nomme manque.
    fn script_print(
        &self,
        u: &Unit,
        exe_print: &str,
        env: &[(String, String)],
        previous: &Output,
    ) -> Option<String> {
        let mut h = Sha256Stream::new();
        h.update(exe_print.as_bytes());
        // `NUM_JOBS` suit `-j` : comme cargo, il ne relance pas le script.
        for (k, v) in env.iter().filter(|(k, _)| k != "NUM_JOBS") {
            h.update(k.as_bytes());
            h.update(b"=");
            h.update(v.as_bytes());
            h.update(&[0]);
        }
        let dir = self.root.join(&u.manifest_dir);
        if previous.rerun_if_changed.is_empty() {
            hash_path(&mut h, &dir)?;
        } else {
            for p in &previous.rerun_if_changed {
                hash_path(&mut h, &dir.join(p))?;
            }
        }
        for var in &previous.rerun_if_env_changed {
            h.update(var.as_bytes());
            h.update(b"=");
            if let Ok(v) = std::env::var(var) {
                h.update(v.as_bytes());
            }
            h.update(&[0]);
        }
        Some(hex(h))
    }

    fn run_script(
        &self,
        graph: &Graph,
        cx: &Context,
        u: &Unit,
        inputs: &BTreeMap<usize, Done>,
        lines: &mut Vec<String>,
    ) -> Result<Done, String> {
        let exe_print = u
            .script
            .and_then(|b| inputs.get(&b))
            .map(|d| d.print.clone())
            .unwrap_or_default();
        let env = self.script_env(graph, cx, u, inputs);
        let mark = cx.marks.join(u.mark_name());
        let saved = self.root.join(output_file(u));
        let previous = fs::read_to_string(&saved)
            .ok()
            .and_then(|t| Output::parse(&t).ok().map(|o| (t, o)));
        if let Some((text, output)) = &previous {
            let current = self.script_print(u, &exe_print, &env, output);
            if current.is_some()
                && fs::read_to_string(&mark).ok() == current
                && self.root.join(&u.out_dir).is_dir()
            {
                lines.push(format!("       Fresh {} (build script)", u.package));
                return Ok(Done {
                    print: run_print(current.as_deref().unwrap_or(""), text),
                    output: Some(output.clone()),
                    built: false,
                });
            }
        }
        let exe = self.script_executable(graph, u);
        lines.push(format!("     Running {} (build script)", u.package));
        if self.verbose {
            lines.push(format!("     Running `{}`", command_line(&exe, &[])));
        }
        let _ = fs::remove_file(&mark);
        let out_dir = self.root.join(&u.out_dir);
        fs::create_dir_all(&out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        let mut cmd = Command::new(&exe);
        cmd.current_dir(self.root.join(&u.manifest_dir))
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null());
        limit(&mut cmd, self.job_memory, self.link_memory);
        let _held = sandbox::confine(&mut cmd, self.root, &out_dir)?;
        let result = cmd.output().map_err(|e| spawn_error(&exe, &e))?;
        let text = String::from_utf8_lossy(&result.stdout).into_owned();
        if !result.status.success() {
            return Err(format!(
                "build script of `{}` failed ({})\n--- stdout\n{text}--- stderr\n{}",
                u.package,
                result.status,
                String::from_utf8_lossy(&result.stderr)
            ));
        }
        let output = Output::parse(&text).map_err(|e| format!("`{}`: {e}", u.package))?;
        for w in &output.warnings {
            lines.push(format!("warning: {}@{}: {w}", u.package, "build"));
        }
        fs::write(&saved, &text).map_err(|e| format!("{}: {e}", saved.display()))?;
        let print = self
            .script_print(u, &exe_print, &env, &output)
            .ok_or_else(|| {
                format!(
                    "build script of `{}`: a rerun-if-changed path is missing",
                    u.package
                )
            })?;
        fs::write(&mark, &print).map_err(|e| format!("{}: {e}", mark.display()))?;
        Ok(Done {
            print: run_print(&print, &text),
            output: Some(output),
            built: true,
        })
    }
}

/// Ce qu'un script lancé transmet à ses dépendantes : son empreinte et sa
/// sortie.
fn run_print(print: &str, text: &str) -> String {
    let mut h = Sha256Stream::new();
    h.update(print.as_bytes());
    h.update(&[0]);
    h.update(text.as_bytes());
    hex(h)
}

/// Le bac à sable d'un script de construction.
#[cfg(not(target_os = "silex"))]
mod sandbox {
    use std::path::Path;
    use std::process::Command;

    /// Rien à garder sur l'hôte.
    pub struct Held;

    /// Sur l'hôte, comme cargo : rien.
    ///
    /// # Errors
    ///
    /// Jamais.
    pub fn confine(_cmd: &mut Command, _root: &Path, _out_dir: &Path) -> Result<Held, String> {
        Ok(Held)
    }
}

/// Le bac à sable d'un script de construction, sous Silex : le script ne
/// reçoit rien de `sbuild` (ni journal, ni fichiers, ni espace de noms),
/// seulement ses flux, l'espace de travail en lecture seule et son
/// `OUT_DIR` en écriture, chacun par une poignée dérivée bornée à ce
/// dossier et montée au même chemin.
#[cfg(target_os = "silex")]
mod sandbox {
    use std::os::silex::fs::{Derived, derive};
    use std::os::silex::io::AsRawHandle;
    use std::os::silex::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    /// Droit `SEND` de Basalte : appeler le service, sans pouvoir donner
    /// la poignée plus loin (pas de `DUPLICATE`).
    const SEND: u64 = 16;

    /// Les poignées dérivées, gardées jusqu'au lancement, fermées à la fin
    /// (l'enfant garde les siennes).
    pub struct Held {
        _source: Derived,
        _output: Derived,
    }

    /// Confine `cmd`.
    ///
    /// # Errors
    ///
    /// Une dérivation refusée par le service de fichiers.
    pub fn confine(cmd: &mut Command, root: &Path, out_dir: &Path) -> Result<Held, String> {
        let source = derive(root, false).map_err(|e| format!("{}: {e}", root.display()))?;
        let output = derive(out_dir, true).map_err(|e| format!("{}: {e}", out_dir.display()))?;
        cmd.sandbox()
            .mount(&root.display().to_string(), source.as_raw_handle(), SEND)
            .mount(&out_dir.display().to_string(), output.as_raw_handle(), SEND);
        Ok(Held {
            _source: source,
            _output: output,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guillemets() {
        let line = command_line(
            Path::new("rustc"),
            &[
                "--cfg".into(),
                "feature=\"x\"".into(),
                "--deny=clippy::a".into(),
                "a'b".into(),
            ],
        );
        assert_eq!(
            line,
            r#"rustc --cfg 'feature="x"' '--deny=clippy::a' 'a'\''b'"#
        );
    }

    #[test]
    fn fichier_de_dependances() {
        let text = "/t/libx-1.rmeta: a/src/lib.rs a/src/mon\\ module.rs\n\n\
                    /t/x-1.d: a/src/lib.rs a/src/mon\\ module.rs\n\n\
                    a/src/lib.rs:\na/src/mon\\ module.rs:\n\n# env-dep:X=1\n";
        assert_eq!(
            dep_info_sources(text),
            [
                PathBuf::from("a/src/lib.rs"),
                PathBuf::from("a/src/mon module.rs")
            ]
        );
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/essais")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn empreinte_du_contenu() {
        let dir = scratch("empreinte");
        fs::write(dir.join("lib.rs"), "fn a() {}").unwrap();
        let src = [PathBuf::from("lib.rs")];
        let args = ["--x".to_owned()];
        let f = |v: &str, env: &[(String, String)], src: &[PathBuf], deps: &[String]| {
            fingerprint(&dir, v, &args, env, src, deps)
        };
        let one = f("v", &[], &src, &[]).unwrap();
        // Même contenu réécrit (date changée) : même empreinte.
        fs::write(dir.join("lib.rs"), "fn a() {}").unwrap();
        assert_eq!(f("v", &[], &src, &[]).unwrap(), one);
        assert_ne!(
            f("v", &[("A".into(), "1".into())], &src, &[]),
            Some(one.clone())
        );
        fs::write(dir.join("lib.rs"), "fn b() {}").unwrap();
        assert_ne!(f("v", &[], &src, &[]).unwrap(), one);
        assert_ne!(f("w", &[], &src, &[]), Some(one.clone()));
        assert_ne!(f("v", &[], &src, &["d".into()]), Some(one));
        assert!(f("v", &[], &[PathBuf::from("absent")], &[]).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn taches_selon_la_memoire() {
        const MIB: u64 = 1 << 20;
        assert_eq!(jobs_for(8, None, 600 * MIB, 64 * MIB), Ok(8));
        assert_eq!(jobs_for(0, None, 0, 0), Ok(1));
        assert_eq!(jobs_for(4, Some(1400 * MIB), 600 * MIB, 64 * MIB), Ok(2));
        assert_eq!(jobs_for(1, Some(1400 * MIB), 600 * MIB, 64 * MIB), Ok(1));
        let err = jobs_for(4, Some(600 * MIB), 600 * MIB, 64 * MIB).unwrap_err();
        assert!(err.starts_with("quota.memory: "), "{err}");
    }

    #[test]
    fn verrou() {
        let dir = scratch("verrou");
        let lock = Lock::take(&dir).unwrap();
        let err = Lock::take(&dir).err().unwrap();
        assert!(err.contains("locked by another sbuild"), "{err}");
        drop(lock);
        let _again = Lock::take(&dir).unwrap();
    }

    #[test]
    fn dossier_entier() {
        let dir = scratch("dossier");
        fs::create_dir_all(dir.join("p/src")).unwrap();
        fs::create_dir_all(dir.join("p/target")).unwrap();
        fs::write(dir.join("p/src/lib.rs"), "a").unwrap();
        let print = || {
            let mut h = Sha256Stream::new();
            hash_path(&mut h, &dir.join("p")).unwrap();
            hex(h)
        };
        let one = print();
        // `target` ne compte pas ; une source, si.
        fs::write(dir.join("p/target/x"), "b").unwrap();
        assert_eq!(print(), one);
        fs::write(dir.join("p/src/lib.rs"), "c").unwrap();
        assert_ne!(print(), one);
        fs::remove_dir_all(&dir).unwrap();
    }
}
