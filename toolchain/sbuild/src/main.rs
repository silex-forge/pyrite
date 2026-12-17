//! `sbuild build [options]` : construit des bibliothèques d'un espace de
//! travail Cargo. `sbuild plan --target <cible>` : écrit le plan
//! (`cargo metadata`), sur l'hôte seulement.

use std::path::PathBuf;
use std::process::{Command, ExitCode};

use sbuild::features::{self, Request};
use sbuild::manifest;
use sbuild::plan::Plan;
use sbuild::run::Build;
use sbuild::units::{self, Settings};

const USAGE: &str = "usage: sbuild build --target <triple> [-p <package>]... [--release] \
[--features <a,b>] [--no-default-features] [--plan <file>] [--target-dir <dir>] \
[--rustc <path>] [--dry-run]\n       sbuild plan --target <triple>";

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
    let graph = units::graph(
        &plan,
        &act,
        &Settings {
            target,
            target_dir: &target_dir,
            profile: &profile,
            rustflags: &rustflags,
        },
    )?;
    let rustc = o.rustc.clone().unwrap_or_else(|| PathBuf::from("rustc"));
    let started = std::time::Instant::now();
    let report = Build {
        root: &root,
        rustc: &rustc,
        dry_run: o.dry_run,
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
