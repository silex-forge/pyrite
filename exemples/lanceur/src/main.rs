//! `pyrite-lanceur` : le service qu'`init` démarre quand Pyrite essaie un
//! programme sous Silex (`scripts/silex-run.sh`, le `runner` de Cargo).
//!
//! - Ses arguments sont écrits par l'hôte dans la section `.pyrite_args`
//!   de cet exécutable (`objcopy --update-section`) : 4 octets de longueur
//!   (petit-boutiste), puis les arguments séparés par un octet nul. Un
//!   service lancé par `init` n'a pas d'autre moyen d'en recevoir.
//! - Il crée `/tmp` sur le volume (le dossier temporaire de `std`, que
//!   des essais emploient), s'il ne l'est pas déjà.
//! - Il lance `test` (le programme essayé, dans l'image de démarrage) avec
//!   ces arguments, lui transmet son journal et ses fichiers, et prend sa
//!   sortie et son erreur par des tuyaux.
//! - S'il a une deuxième capacité `endpoint:` (le service de la chaîne,
//!   `pyrite-toolchaind`, quand `PYRITE_TOOLCHAIN` le demande), il la
//!   monte sous `/toolchain` dans l'espace de noms de `test`, que `test`
//!   transmet à ses propres enfants.
//! - S'il en a une troisième (le volume de travail, `pyrite-workd`, quand
//!   `PYRITE_WORK` le demande), il la monte sous `/work` de même.
//! - Il recopie leurs lignes au journal **au débit que lui accorde le
//!   manifeste de l'exécuteur** (`log:rate=8K` depuis Basalte 0.14.0 : une
//!   rafale de 16 Kio, puis 8 Kio par seconde, chaque ligne coûtant sa
//!   longueur plus 32 octets) : une ligne refusée pour le débit serait
//!   perdue, ce que montrent les essais de `core` sans cadence (220
//!   lignes perdues à 8 Kio/s).
//! - Enfin `pyrite-run: exit <code>` (ou 101 pour un programme mort d'une
//!   faute ou tué, après une ligne qui le dit), et il finit avec 0.

use std::io::{BufRead, BufReader, Read};
use std::os::silex::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Taille de la section des arguments.
const ARGS_BYTES: usize = 4096;

#[used]
#[unsafe(link_section = ".pyrite_args")]
static ARGS: [u8; ARGS_BYTES] = [0; ARGS_BYTES];

/// Quota du programme essayé, sauf s'il est donné en tête des arguments
/// (`pyrite-lanceur:quota=<octets>`, `PYRITE_QUOTA_ENFANT` de
/// `scripts/silex-run.sh`).
const CHILD_QUOTA: u64 = 128 << 20;

/// Où le programme essayé voit la deuxième capacité `endpoint:` du
/// lanceur, s'il en a une : le service de la chaîne (`pyrite-toolchaind`).
const TOOLCHAIN: &str = "/toolchain";

/// Où il voit la troisième : le volume de travail (`pyrite-workd`).
const WORK: &str = "/work";

/// Droits du point d'appel monté : appeler, et le redonner.
const SEND: u64 = 16;
const DUPLICATE: u64 = 64;

/// Préfixe de l'argument qui donne le quota du programme essayé.
const QUOTA_ARG: &str = "pyrite-lanceur:quota=";

/// Le quota du programme essayé et ses arguments.
fn quota_and_args(mut args: Vec<String>) -> (u64, Vec<String>) {
    let quota = args
        .first()
        .and_then(|first| first.strip_prefix(QUOTA_ARG))
        .and_then(|bytes| bytes.parse().ok());
    match quota {
        Some(quota) => {
            args.remove(0);
            (quota, args)
        }
        None => (CHILD_QUOTA, args),
    }
}

/// Débit du journal accordé par le manifeste (`log:rate=8K`), un peu sous
/// la valeur du noyau pour ne jamais être refusé.
const BURST: f64 = 16384.0;
const BYTES_PER_SECOND: f64 = 7800.0;
const LINE_COST: f64 = 32.0;
const LINE_MAX: usize = 120;

/// Seau de jetons du journal, tenu par tous les fils qui y écrivent.
struct Pace {
    tokens: f64,
    at: Instant,
}

impl Pace {
    fn line(&mut self, line: &str) {
        let line = cut(line);
        let cost = line.len() as f64 + LINE_COST;
        let now = Instant::now();
        self.tokens =
            (self.tokens + now.duration_since(self.at).as_secs_f64() * BYTES_PER_SECOND).min(BURST);
        self.at = now;
        if self.tokens < cost {
            std::thread::sleep(Duration::from_secs_f64(
                (cost - self.tokens) / BYTES_PER_SECOND,
            ));
            self.tokens = cost;
            self.at = Instant::now();
        }
        self.tokens -= cost;
        println!("{line}");
    }
}

/// La ligne coupée à ce que le noyau garde, sur une frontière de
/// caractère.
fn cut(line: &str) -> &str {
    let mut end = line.len().min(LINE_MAX);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    &line[..end]
}

/// Les arguments de la section, lus sans que l'optimiseur suppose leur
/// valeur (l'hôte les écrit après la construction).
fn args() -> Vec<String> {
    let raw = unsafe { std::ptr::read_volatile(&raw const ARGS) };
    let len = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let body = &raw[4..(4 + len).min(ARGS_BYTES)];
    if body.is_empty() {
        return Vec::new();
    }
    body.split(|&b| b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect()
}

fn relay(stream: impl Read, pace: &Mutex<Pace>) {
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { break };
        pace.lock().unwrap_or_else(|p| p.into_inner()).line(&line);
    }
}

fn main() {
    let pace = Mutex::new(Pace {
        tokens: BURST / 2.0,
        at: Instant::now(),
    });
    let (quota, args) = quota_and_args(args());
    // Le dossier temporaire de `std` (`env::temp_dir`), que les essais
    // emploient : le volume ne le porte pas. Déjà là, ou pas de service de
    // fichiers : rien à faire.
    let _ = std::fs::create_dir("/tmp");
    let mut command = Command::new("test");
    if let Some(toolchain) = std::os::silex::env::endpoints().nth(1) {
        command.mount(TOOLCHAIN, toolchain, SEND | DUPLICATE);
    }
    if let Some(work) = std::os::silex::env::endpoints().nth(2) {
        command.mount(WORK, work, SEND | DUPLICATE);
    }
    let child = command
        .args(args)
        .quota(quota)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(e) => {
            pace.lock()
                .unwrap()
                .line(&format!("pyrite-run: cannot launch: {e}"));
            pace.lock().unwrap().line("pyrite-run: exit 101");
            return;
        }
    };
    let (out, err) = (child.stdout.take(), child.stderr.take());
    std::thread::scope(|s| {
        if let Some(err) = err {
            s.spawn(|| relay(err, &pace));
        }
        if let Some(out) = out {
            relay(out, &pace);
        }
    });
    let code = match child.wait() {
        Ok(status) => match (status.code(), status.fault()) {
            (Some(code), _) if (0..=255).contains(&code) => code,
            (Some(code), _) => {
                pace.lock()
                    .unwrap()
                    .line(&format!("pyrite-run: aborted ({code:#x})"));
                101
            }
            (None, Some((vector, address))) => {
                pace.lock().unwrap().line(&format!(
                    "pyrite-run: fault: vector {vector} at {address:#x}"
                ));
                101
            }
            (None, None) => {
                pace.lock().unwrap().line("pyrite-run: killed");
                101
            }
        },
        Err(e) => {
            pace.lock().unwrap().line(&format!("pyrite-run: wait: {e}"));
            101
        }
    };
    pace.lock()
        .unwrap()
        .line(&format!("pyrite-run: exit {code}"));
}
