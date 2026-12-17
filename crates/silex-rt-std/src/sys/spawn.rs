//! Lancer un programme (`std::process::Command`) : le chargeur de Basalte
//! (`basalte_sys::spawn::Loader`, celui d'`init`), une image tirée de
//! l'image de démarrage, une notification de fin par enfant.
//!
//! Adresses : la fenêtre de travail du chargeur est à 2 Tio (1 Gio),
//! l'image de démarrage projetée en lecture à 3 Tio.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU8, Ordering};

use basalte_sys::spawn::{Command, Loader, Mounts};
pub use basalte_sys::spawn::{Grant, Mount};
use basalte_sys::{
    ACCESS_READ, CAUSE_EXITED, CAUSE_FAULT, Error, INIT_SELF, MAX_MAP_PAGES, PROCESS_DEAD,
};

const PAGE: u64 = 4096;
const SCRATCH_VA: u64 = 2 << 40;
const BOOT_VA: u64 = 3 << 40;
/// Bit de fin d'un enfant sur sa notification.
const ENDED: u64 = 1;

/// Le chargeur, à un seul utilisateur à la fois (contrat de [`spawn`]).
struct LoaderCell(UnsafeCell<Loader>);

// SAFETY: n'est touché que par `spawn`, dont l'appelant sérialise les
// appels.
unsafe impl Sync for LoaderCell {}

// SAFETY: `[SCRATCH_VA, SCRATCH_VA + 1 Gio)` n'est projetée par rien
// d'autre dans un processus de `std` (tas à 512 Gio, fils à 1 Tio, image
// de démarrage à 3 Tio, tuyaux à 4 Tio) ; un seul chargeur s'en sert.
static LOADER: LoaderCell = LoaderCell(UnsafeCell::new(unsafe { Loader::new(SCRATCH_VA) }));

/// Image de démarrage : 0 pas encore projetée, 1 en cours, 2 projetée,
/// 3 absente.
static BOOT_STATE: AtomicU8 = AtomicU8::new(0);
static BOOT_PAGES: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// L'image de démarrage, projetée en lecture à la première demande.
/// Capacité : `boot-image` du bloc de départ, ou la poignée nommée `boot`
/// (droits `READ`, `MAP`) ; `handle_info`, `memory_map` par la poignée du
/// processus lui-même.
fn boot_image() -> Option<basalte_bootimg::Image<'static>> {
    loop {
        match BOOT_STATE.compare_exchange(0, 1, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => {
                let pages = map_boot().unwrap_or(0);
                BOOT_PAGES.store(pages, Ordering::Relaxed);
                BOOT_STATE.store(if pages == 0 { 3 } else { 2 }, Ordering::Release);
            }
            Err(1) => basalte_sys::thread_yield(),
            Err(2) => break,
            Err(_) => return None,
        }
    }
    let pages = BOOT_PAGES.load(Ordering::Relaxed);
    let len = usize::try_from(pages.checked_mul(PAGE)?).ok()?;
    let at = usize::try_from(BOOT_VA).ok()?;
    // SAFETY: `pages` pages projetées en lecture à `BOOT_VA` par `map_boot`,
    // jamais retirées.
    let bytes = unsafe { core::slice::from_raw_parts(core::ptr::with_exposed_provenance(at), len) };
    basalte_bootimg::Image::parse(bytes).ok()
}

fn map_boot() -> Option<u64> {
    let boot = super::BOOT.load(Ordering::Relaxed);
    if boot == 0 {
        return None;
    }
    let pages = basalte_sys::handle_info(boot, 0)
        .ok()?
        .bytes
        .checked_div(PAGE)?;
    let mut done: u64 = 0;
    while done < pages {
        let n = pages.saturating_sub(done).min(MAX_MAP_PAGES);
        let at = done.checked_mul(PAGE)?.checked_add(BOOT_VA)?;
        basalte_sys::memory_map(u64::from(INIT_SELF), boot, at, done, n, ACCESS_READ).ok()?;
        done = done.saturating_add(n);
    }
    Some(pages)
}

/// L'exécutable `name` de l'image de démarrage, s'il y est.
#[must_use]
pub fn boot_program(name: &str) -> Option<&'static [u8]> {
    let image = boot_image()?;
    let entry = image.find(name)?;
    Some(image.bytes(&entry))
}

/// Une notification neuve, donnée à un enfant sous le nom `stdout.null`
/// ou `stderr.null` pour lui dire que ce flux est fermé. Capacité :
/// `notification_create`.
///
/// # Errors
///
/// Le refus du noyau.
pub fn null_marker() -> Result<u64, Error> {
    basalte_sys::notification_create()
}

/// Ferme une poignée de ce processus. Capacité : `handle_close`.
pub fn close_handle(handle: u64) {
    let _ = basalte_sys::handle_close(handle);
}

/// Droits que ce processus tient sur `handle`.
#[must_use]
pub fn rights_of(handle: u64) -> Option<u64> {
    basalte_sys::handle_info(handle, 0)
        .ok()
        .map(|info| info.word >> 8 & 0xFFFF)
}

/// Un enfant lancé.
#[derive(Debug)]
pub struct Spawned {
    /// Poignée du processus (`MANAGE`).
    pub process: u64,
    /// Notification de fin (bit 1).
    pub ended: u64,
}

/// Pourquoi un lancement a échoué.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnError {
    /// Le chargeur a refusé (raison en octets : `elf`, `process`,
    /// `grant`…).
    Loader(&'static [u8]),
    /// Le noyau a refusé la notification de fin.
    Kernel(Error),
}

/// Ce qu'on demande au lancement.
#[derive(Debug)]
pub struct Request<'a> {
    /// Exécutable indépendant de la position.
    pub image: &'a [u8],
    /// Arguments, le nom du programme d'abord.
    pub args: &'a [&'a str],
    /// Environnement.
    pub env: &'a [(&'a str, &'a str)],
    /// Dossier courant.
    pub cwd: &'a str,
    /// Poignées données, sous leur nom.
    pub grants: &'a [Grant<'a>],
    /// Espace de noms de l'enfant (vide : bloc de lancement de version 1,
    /// sans espace de noms). L'enfant peut le transmettre aux siens.
    pub mounts: &'a [Mount<'a>],
    /// Pages de quota, prises sur celui de ce processus.
    pub quota_pages: u64,
}

/// Lance un enfant. Capacités : `notification_create` (sa fin), puis
/// celles du chargeur : `process_create` sur le quota de ce processus,
/// `memory_create` à son compte, `memory_map` chez lui, `process_grant`
/// des seules poignées nommées et de celles de l'espace de noms,
/// `thread_create`, `process_start`.
///
/// # Safety
///
/// Un seul appel à la fois dans le processus (le chargeur n'a qu'une
/// fenêtre de travail) : l'appelant sérialise.
///
/// # Errors
///
/// [`SpawnError`] ; rien ne reste de l'enfant commencé.
pub unsafe fn spawn(request: &Request<'_>) -> Result<Spawned, SpawnError> {
    let ended = basalte_sys::notification_create().map_err(SpawnError::Kernel)?;
    let random = || super::hardware_random().unwrap_or_else(super::cycle_counter);
    let command = Command {
        image: request.image,
        quota: request.quota_pages,
        band: 1,
        end_notification: ended,
        end_bits: ENDED,
        grants: request.grants,
        args: request.args,
        env: request.env,
        cwd: request.cwd,
        random: [random(), random()],
    };
    // SAFETY: par le contrat, personne d'autre n'emprunte le chargeur.
    let loader = unsafe { &mut *LOADER.0.get() };
    let spawned = if request.mounts.is_empty() {
        loader.spawn(&command)
    } else {
        let mounts = Mounts {
            inherit: true,
            entries: request.mounts,
        };
        loader.spawn_in(&command, &mounts)
    };
    match spawned {
        Ok(child) => Ok(Spawned {
            process: child.process,
            ended,
        }),
        Err(why) => {
            let _ = basalte_sys::handle_close(ended);
            Err(SpawnError::Loader(why))
        }
    }
}

/// Comment un enfant a fini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// Sorti avec ce code (les 32 bits bas tels quels).
    Exited(u32),
    /// Mort d'une faute : vecteur, adresse.
    Fault {
        /// Vecteur de l'exception (14 : faute de page).
        vector: u8,
        /// Adresse fautive (ou de l'instruction).
        address: u64,
    },
    /// Tué (`kill`, ou son parent).
    Killed,
}

/// La fin de l'enfant, s'il a fini. Capacité : sa poignée
/// (`process_status`).
#[must_use]
pub fn ending(process: u64) -> Option<Ending> {
    let status = basalte_sys::process_status(process).ok()?;
    if status.state & 0xFF != PROCESS_DEAD {
        return None;
    }
    let cause = status.state >> 8 & 0xFF;
    Some(if cause == CAUSE_EXITED {
        Ending::Exited(u32::try_from(status.code & 0xFFFF_FFFF).unwrap_or(u32::MAX))
    } else if cause == CAUSE_FAULT {
        let vector = u8::try_from(status.state >> 16 & 0xFF).unwrap_or(0);
        let address = basalte_sys::process_fault(process).map_or(0, |f| f.address);
        Ending::Fault { vector, address }
    } else {
        // `CAUSE_KILLED`, ou une cause que ce `std` ne connaît pas.
        Ending::Killed
    })
}

/// Attend la fin de l'enfant. Capacités : sa notification de fin
/// (`wait`), sa poignée (`process_status`). Un refus du noyau rend
/// `Killed` plutôt qu'une attente sans fin, jamais une panique.
#[must_use]
pub fn wait(child: &Spawned) -> Ending {
    loop {
        if let Some(end) = ending(child.process) {
            return end;
        }
        match basalte_sys::wait(child.ended, u64::MAX) {
            Ok(_) => {}
            Err(_) => return ending(child.process).unwrap_or(Ending::Killed),
        }
    }
}

/// Tue l'enfant. Capacité : sa poignée (`MANAGE`, `process_kill`).
///
/// # Errors
///
/// Le refus du noyau.
pub fn kill(child: &Spawned) -> Result<(), Error> {
    basalte_sys::process_kill(child.process)
}

/// Identifiant de l'enfant, donné par le noyau.
#[must_use]
pub fn id(child: &Spawned) -> u64 {
    basalte_sys::process_id(child.process).unwrap_or(0)
}

impl Drop for Spawned {
    /// Ferme les poignées (l'enfant continue). Capacité : `handle_close`.
    fn drop(&mut self) {
        let _ = basalte_sys::handle_close(self.process);
        let _ = basalte_sys::handle_close(self.ended);
    }
}
