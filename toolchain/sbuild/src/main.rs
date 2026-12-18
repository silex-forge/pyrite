//! `sbuild build [options]` : construit des bibliothèques d'un espace de
//! travail Cargo, leurs scripts de construction compris. `sbuild plan
//! --target <cible>` : écrit le plan (`cargo metadata`), sur l'hôte
//! seulement.
//!
//! Mémoire : `--memory <octets>` (ou `SBUILD_MEMORY`) est ce dont `sbuild`
//! dispose, `--job-memory` (ou `SILEX_CHILD_QUOTA`) ce que prend chaque
//! `rustc` ou script, `--reserve` (64 Mio) ce qu'il garde pour lui ; `-j`
//! est ramené à ce qui tient, et la construction refusée par
//! `quota.memory` si rien ne tient. Sous Silex, chaque `rustc` ou script
//! reçoit ce quota, et `rustc` en donne `--link-memory` (le quart par
//! défaut) à ses propres enfants (éditeur de liens, assembleur, macros).

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use sbuild::features::{self, Request};
use sbuild::manifest;
use sbuild::plan::Plan;
use sbuild::run::{self, Build, Lock};
use sbuild::units::{self, Settings};

const USAGE: &str = "usage: sbuild build --target <triple> [-p <package>]... [--release] \
[--features <a,b>] [--no-default-features] [--plan <file>] [--target-dir <dir>] \
[--rustc <path>] [--dry-run] [-v] [-j <n>] [--memory <bytes>] [--job-memory <bytes>] \
[--reserve <bytes>] [--link-memory <bytes>]\n       sbuild plan --target <triple>";

/// Ce que `sbuild` garde pour lui par défaut.
const RESERVE: u64 = 64 << 20;

#[derive(Default)]
struct Options {
    target: Option<String>,
    packages: Vec<String>,
    release: bool,
    features: Vec<String>,
    no_default: bool,
    plan: Option<PathBuf>,
    target_dir: Option<PathBuf>,
    rustc: Option<PathBuf>,
    dry_run: bool,
    verbose: bool,
    jobs: Option<usize>,
    memory: Option<u64>,
    job_memory: Option<u64>,
    reserve: Option<u64>,
    link_memory: Option<u64>,
}

fn number<T: std::str::FromStr>(option: &str, v: &str) -> Result<T, String> {
    v.trim()
        .parse()
        .map_err(|_| format!("`{option}`: not a number: `{v}`"))
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("`{a}` needs a value"))
        };
        match a.as_str() {
            "--target" => o.target = Some(value()?),
            "-p" | "--package" => o.packages.push(value()?),
            "--release" | "-r" => o.release = true,
            "--features" | "-F" => o.features.extend(
                value()?
                    .split([',', ' '])
                    .filter(|f| !f.is_empty())
                    .map(str::to_owned),
            ),
            "--no-default-features" => o.no_default = true,
            "--plan" => o.plan = Some(value()?.into()),
            "--target-dir" => o.target_dir = Some(value()?.into()),
            "--rustc" => o.rustc = Some(value()?.into()),
            "--dry-run" => o.dry_run = true,
            "-v" | "--verbose" => o.verbose = true,
            "-j" | "--jobs" => o.jobs = Some(number(a, &value()?)?),
            "--memory" => o.memory = Some(number(a, &value()?)?),
            "--job-memory" => o.job_memory = Some(number(a, &value()?)?),
            "--reserve" => o.reserve = Some(number(a, &value()?)?),
            "--link-memory" => o.link_memory = Some(number(a, &value()?)?),
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(o)
}

fn plan(o: &Options) -> Result<(), String> {
    let target = o.target.as_deref().ok_or("--target is required")?;
    let status = Command::new("cargo")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--all-features",
        ])
        .args(["--filter-platform", target])
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "cargo metadata failed".into())
}

fn build(o: &Options) -> Result<(), String> {
    let target = o.target.as_deref().ok_or("--target is required")?;
    // La mémoire d'abord : un refus ne lance rien.
    let env_number = |k: &str| std::env::var(k).ok().and_then(|v| v.trim().parse().ok());
    let memory = o.memory.or_else(|| env_number("SBUILD_MEMORY"));
    let job_memory = o
        .job_memory
        .or_else(|| env_number("SILEX_CHILD_QUOTA"))
        .unwrap_or(0);
    let requested = o
        .jobs
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZero::get));
    let jobs = run::jobs_for(requested, memory, job_memory, o.reserve.unwrap_or(RESERVE))?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let plan_path = o
        .plan
        .clone()
        .unwrap_or_else(|| root.join("sbuild-plan.json"));
    let json = std::fs::read_to_string(&plan_path)
        .map_err(|e| format!("{}: {e} (make it with `sbuild plan`)", plan_path.display()))?;
    let plan = Plan::parse(&json, &root)?;
    let packages: Vec<String> = if o.packages.is_empty() {
        plan.packages
            .values()
            .filter(|p| p.member)
            .map(|p| p.name.clone())
            .collect()
    } else {
        o.packages.clone()
    };
    if !o.features.is_empty() && packages.len() != 1 {
        return Err("--features needs exactly one -p".into());
    }
    let requests: Vec<Request> = packages
        .iter()
        .map(|p| Request {
            package: p.clone(),
            features: o.features.clone(),
            default_features: !o.no_default,
        })
        .collect();
    let act = features::resolve(&plan, &requests)?;
    let root_manifest = manifest::read(&root.join("Cargo.toml"))?;
    let profile = manifest::profile(&root_manifest, o.release)?;
    let rustflags = manifest::rustflags_from(&root, target, |k| std::env::var(k).ok())?;
    let target_dir = o.target_dir.clone().unwrap_or_else(|| root.join("target"));
    let rustc = o.rustc.clone().unwrap_or_else(|| PathBuf::from("rustc"));
    let env = |k: &str| std::env::var(k).ok();
    let target_linker = manifest::linker_from(&root, target, env)?;
    // `rustc -vV` une fois : sous Silex, chaque lancement coûte sa lecture.
    let version = if o.dry_run && !plan.packages.values().any(|p| p.build_script().is_some()) {
        String::new()
    } else {
        run::rustc_version(&rustc, job_memory)?
    };
    let host_linker = match run::host_of(&version).as_str() {
        "" => None,
        host => manifest::linker_from(&root, host, env)?,
    };
    let graph = units::graph(
        &plan,
        &act,
        &Settings {
            target,
            target_dir: &target_dir,
            profile: &profile,
            rustflags: &rustflags,
            primary: &packages,
            target_linker: target_linker.as_deref(),
            host_linker: host_linker.as_deref(),
        },
    )?;
    let _lock = if o.dry_run {
        None
    } else {
        if let Some(m) = memory {
            println!(
                "        Jobs {jobs} (of {requested}; {job_memory} bytes each, {m} available)"
            );
        }
        Some(Lock::take(&target_dir)?)
    };
    let started = std::time::Instant::now();
    let report = Build {
        root: &root,
        rustc: &rustc,
        dry_run: o.dry_run,
        verbose: o.verbose,
        jobs,
        target,
        rustflags: &rustflags,
        version: &version,
        job_memory,
        link_memory: o.link_memory.unwrap_or(job_memory / 4),
    }
    .run(&graph, &mut std::io::stdout())?;
    if !o.dry_run {
        println!(
            "    Finished {} built, {} fresh in {:.2}s",
            report.built.len(),
            report.fresh.len(),
            started.elapsed().as_secs_f64()
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((cmd, rest)) if cmd == "build" => parse(rest).and_then(|o| build(&o)),
        Some((cmd, rest)) if cmd == "plan" => parse(rest).and_then(|o| plan(&o)),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("sbuild: {e}");
            ExitCode::FAILURE
        }
    }
}
