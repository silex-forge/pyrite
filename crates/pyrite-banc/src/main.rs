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
        Ok(true) if options.relay.is_some() => relay_code(&options),
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) if options.relay.is_some() => ExitCode::from(101),
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("banc : {why}");
            ExitCode::from(2)
        }
    }
}

/// Mode relais : les lignes du service sur la sortie standard, et son code
/// (101 s'il n'en annonce pas, comme un test en échec).
fn relay_code(options: &Options) -> ExitCode {
    let service = options.relay.as_deref().unwrap_or_default();
    let log = std::fs::read_to_string(options.work.join("serie.log")).unwrap_or_default();
    let relayed = pyrite_banc::relayed(&log, service);
    for line in &relayed.lines {
        println!("{line}");
    }
    match relayed.code.and_then(|c| u8::try_from(c).ok()) {
        Some(code) => ExitCode::from(code),
        None => {
            eprintln!("banc : {service} n'a pas annoncé de code lisible");
            ExitCode::from(101)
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
    let mut builder = Builder::new(Ovmf::locate("PYRITE")?, &options.work)
        .esp(Esp::Dir(options.esp.clone()))
        .kvm(kvm)
        .debug_exit(true)
        .arg("-smp")
        .arg(options.smp.to_string());
    // Un second `-cpu` remplace celui de `gres-banc` (QEMU garde le dernier).
    if let (false, Some(model)) = (kvm, &options.emulated_cpu) {
        builder = builder.arg("-cpu").arg(model.as_str());
    }
    if let Some(mib) = options.memory_mib {
        builder = builder.memory_mib(mib);
    }
    let mut machine = builder.start()?;
    let got = machine.wait_exit(Duration::from_secs(options.timeout_s))?;
    let log = machine.log();
    let problems = verdict(&log, &options.expected, &options.refused, options.exit, got);
    if problems.is_empty() {
        if options.relay.is_some() {
            eprintln!("banc : réussi ({mode})");
            return Ok(true);
        }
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
