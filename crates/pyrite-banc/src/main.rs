//! `pyrite-banc` : démarre une partition de démarrage sous QEMU par
//! `gres-banc` (KVM si l'hôte l'offre et que `--sans-kvm` n'est pas
//! donné), attend que QEMU finisse de lui-même (port `isa-debug-exit`),
//! puis juge le journal série et le code de sortie.
//!
//! Code de sortie : 0 réussi, 1 scénario en échec, 2 ligne de commande ou
//! banc en défaut.

use std::process::ExitCode;
use std::time::Duration;

use gres_banc::machine::{Esp, kvm_usable};
use gres_banc::{Builder, Ovmf, machine};
use pyrite_banc::{Options, USAGE, verdict};

/// Lignes de la fin du journal montrées sur un échec.
const TAIL_LINES: usize = 30;

fn main() -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(why) => {
            eprintln!("{why}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("banc : {why}");
            ExitCode::from(2)
        }
    }
}

/// Lance la machine et juge ; `Ok(false)` : le scénario a échoué.
fn run(options: &Options) -> Result<bool, gres_banc::Error> {
    let kvm = !options.no_kvm && kvm_usable();
    let mode = format!(
        "{}, {} cœur(s)",
        if kvm { "avec KVM" } else { "sans KVM" },
        options.smp
    );
    let mut machine = Builder::new(Ovmf::locate("PYRITE")?, &options.work)
        .esp(Esp::Dir(options.esp.clone()))
        .kvm(kvm)
        .debug_exit(true)
        .arg("-smp")
        .arg(options.smp.to_string())
        .start()?;
    let got = machine.wait_exit(Duration::from_secs(options.timeout_s))?;
    let log = machine.log();
    let problems = verdict(&log, &options.expected, &options.refused, options.exit, got);
    if problems.is_empty() {
        println!("réussi ({mode})");
        return Ok(true);
    }
    for problem in &problems {
        eprintln!("{problem}");
    }
    eprintln!("--- fin du journal");
    eprintln!("{}", machine::tail(&log, TAIL_LINES));
    eprintln!("ÉCHEC ({mode})");
    Ok(false)
}
