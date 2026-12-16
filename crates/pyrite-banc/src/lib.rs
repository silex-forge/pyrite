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
}

/// Usage, rendu avec chaque erreur de ligne de commande.
pub const USAGE: &str = "usage : pyrite-banc --esp <dossier> --travail <dossier> --sortie <code> \
[--sans-kvm] [--delai <s>] [--smp <cœurs>] [--attendu <ligne>]… [--interdit <ligne>]…";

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

#[cfg(test)]
mod tests;
