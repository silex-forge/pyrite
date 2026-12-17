//! Banc des scénarios QEMU de Pyrite — **outil de l'hôte**.
//!
//! La machine (OVMF, q35, KVM ou émulation, journal série, port de sortie
//! `isa-debug-exit`) vient de `gres-banc`, le banc commun de Silex. Ici ne
//! reste que ce qui est propre aux scénarios de Pyrite : lire la ligne de
//! commande ([`Options::parse`]) et juger un journal ([`verdict`]).

use std::path::PathBuf;

/// Délai par défaut d'un scénario, en secondes.
pub const DEFAULT_TIMEOUT_S: u64 = 180;

/// Ce que demande la ligne de commande.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Dossier présenté comme partition de démarrage (`EFI/BOOT/…`).
    pub esp: PathBuf,
    /// Dossier de travail : variables d'OVMF, journal série.
    pub work: PathBuf,
    /// Code de sortie de QEMU attendu.
    pub exit: i32,
    /// Émulation pure, même si l'hôte offre KVM.
    pub no_kvm: bool,
    /// Délai, en secondes.
    pub timeout_s: u64,
    /// Lignes que le journal doit contenir.
    pub expected: Vec<String>,
    /// Lignes que le journal ne doit pas contenir.
    pub refused: Vec<String>,
    /// Cœurs de la machine (`-smp`), 1 au moins.
    pub smp: u32,
    /// Service dont les lignes sont rendues sur la sortie standard, et
    /// dont la ligne `pyrite-run: exit <code>` donne le code de sortie du
    /// banc (exécuteur de tests, `scripts/silex-run.sh`).
    pub relay: Option<String>,
    /// Modèle de processeur sous émulation (`-cpu` de QEMU), à la place de
    /// celui de `gres-banc` ; sans effet avec KVM. L'exécuteur d'essais y
    /// met un processeur dont `getrandom` croit le `RDRAND` : le `max` de
    /// QEMU se dit AMD de famille 6, que `getrandom` écarte (les AMD
    /// d'avant la famille 0x17 ont un `RDRAND` défaillant).
    pub emulated_cpu: Option<String>,
    /// Mémoire de la machine, en Mio, à la place du défaut de `gres-banc`
    /// (`rustc` sous Silex en demande davantage).
    pub memory_mib: Option<u32>,
}

/// Usage, rendu avec chaque erreur de ligne de commande.
pub const USAGE: &str = "usage : pyrite-banc --esp <dossier> --travail <dossier> --sortie <code> \
[--sans-kvm] [--delai <s>] [--smp <cœurs>] [--attendu <ligne>]… [--interdit <ligne>]… [--relais <service>] [--processeur-emule <modèle>] [--memoire <Mio>]";

impl Options {
    /// Lit les arguments (sans le nom du programme).
    ///
    /// # Errors
    ///
    /// Option inconnue, valeur absente ou illisible, `--esp`, `--travail`
    /// ou `--sortie` manquant.
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut esp = None;
        let mut work = None;
        let mut exit = None;
        let mut no_kvm = false;
        let mut timeout_s = DEFAULT_TIMEOUT_S;
        let mut expected = Vec::new();
        let mut refused = Vec::new();
        let mut smp = 1;
        let mut relay = None;
        let mut emulated_cpu = None;
        let mut memory_mib = None;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--sans-kvm" {
                no_kvm = true;
                continue;
            }
            let value = args
                .next()
                .ok_or_else(|| format!("{arg} : valeur absente"))?;
            match arg.as_str() {
                "--esp" => esp = Some(PathBuf::from(value)),
                "--travail" => work = Some(PathBuf::from(value)),
                "--sortie" => {
                    exit = Some(
                        value
                            .parse()
                            .map_err(|_| format!("--sortie : nombre attendu, lu « {value} »"))?,
                    );
                }
                "--delai" => {
                    timeout_s = value
                        .parse()
                        .map_err(|_| format!("--delai : secondes attendues, lu « {value} »"))?;
                }
                "--smp" => {
                    smp = value.parse().ok().filter(|&n: &u32| n > 0).ok_or_else(|| {
                        format!("--smp : cœurs attendus (1 au moins), lu « {value} »")
                    })?;
                }
                "--attendu" => expected.push(value),
                "--interdit" => refused.push(value),
                "--relais" => relay = Some(value),
                "--processeur-emule" => emulated_cpu = Some(value),
                "--memoire" => {
                    memory_mib =
                        Some(value.parse().ok().filter(|&n: &u32| n > 0).ok_or_else(|| {
                            format!("--memoire : Mio attendus (1 au moins), lu « {value} »")
                        })?);
                }
                _ => return Err(format!("option inconnue : {arg}")),
            }
        }
        Ok(Self {
            esp: esp.ok_or("--esp manquant")?,
            work: work.ok_or("--travail manquant")?,
            exit: exit.ok_or("--sortie manquant")?,
            no_kvm,
            timeout_s,
            expected,
            refused,
            smp,
            relay,
            emulated_cpu,
            memory_mib,
        })
    }
}

/// Ce qui ne va pas dans `log`, pour un scénario qui attend les lignes
/// `expected`, refuse les lignes `refused` et le code de sortie `exit`
/// (`got` : celui de QEMU). Vide : le scénario est réussi.
#[must_use]
pub fn verdict(
    log: &str,
    expected: &[String],
    refused: &[String],
    exit: i32,
    got: i32,
) -> Vec<String> {
    let mut problems: Vec<String> = expected
        .iter()
        .filter(|line| !log.contains(line.as_str()))
        .map(|line| format!("absent du journal : {line}"))
        .collect();
    problems.extend(
        refused
            .iter()
            .filter(|line| log.contains(line.as_str()))
            .map(|line| format!("interdit au journal : {line}")),
    );
    if got != exit {
        problems.push(format!("QEMU a fini avec {got} ({exit} attendu)"));
    }
    problems
}

/// Marque de la ligne qui donne le code de sortie du programme essayé
/// (écrite par `pyrite-lanceur`).
pub const EXIT_MARK: &str = "pyrite-run: exit ";

/// Ce que le journal dit d'un service relayé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relayed {
    /// Ses lignes, sans le préfixe `<service>: `, sauf celle du code.
    pub lines: Vec<String>,
    /// Le code de la ligne [`EXIT_MARK`], s'il y en a une lisible.
    pub code: Option<i32>,
}

/// Les lignes du service `service` dans `log` et le code de sortie qu'il
/// annonce.
#[must_use]
pub fn relayed(log: &str, service: &str) -> Relayed {
    let prefix = format!("{service}: ");
    let mut relayed = Relayed {
        lines: Vec::new(),
        code: None,
    };
    for line in log
        .lines()
        .filter_map(|line| line.strip_prefix(prefix.as_str()))
    {
        match line
            .strip_prefix(EXIT_MARK)
            .and_then(|c| c.trim().parse().ok())
        {
            Some(code) => relayed.code = Some(code),
            None => relayed.lines.push(line.to_string()),
        }
    }
    relayed
}

#[cfg(test)]
mod tests;
