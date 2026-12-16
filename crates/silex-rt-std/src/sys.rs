//! Les appels au noyau Basalte dont `std` a besoin (cible Silex
//! seulement), par `basalte-sys`.
//!
//! Chaque fonction dit la capacité qu'elle emploie. Aucune ne panique sur
//! une réponse du noyau : une erreur est rendue, ou dite par le code de
//! sortie du processus quand il n'y a plus d'appelant à qui la rendre.
//!
//! Le programme est, en 0.2.0, un service lancé par `init` : il reçoit en
//! `rdi` le mot de départ qui désigne son bloc de départ (capacités reçues
//! et leurs poignées). Le bloc de démarrage de Silex (arguments,
//! environnement, espace de noms, graine), et `silex-spawn` qui l'écrirait,
//! n'existent pas encore (exigence amont, jalon 3.1).

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use core::time::Duration;

use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::start::{Cap, start_block};
use basalte_sys::{EXIT_PANIC, Error, LOG_LINE_MAX};

use crate::line::{LINE_MAX, next_piece};
use crate::time::deadline;

// La découpe des lignes suit la borne du noyau.
const _: () = assert!(LINE_MAX as u64 == LOG_LINE_MAX);

/// Poignée de la capacité `log` du processus ; 0 tant qu'il n'en a pas
/// (les poignées d'un service commencent à 2).
static LOG: AtomicU64 = AtomicU64::new(0);

/// Borne du tas de `std` : 1 Gio d'adresses, pris par tranches de 2 Mio à
/// la demande. Provisoire : la conception (É4, 4) vise 64 Gio d'adresses
/// réservées, qu'attend l'exigence amont A2 (projections fusionnées).
pub const HEAP_BYTES: usize = 1 << 30;

/// Le tas de `std` (`System`) : celui de `basalte-sys`, borné, dont la
/// logique (`basalte-heap`) est essayée sur l'hôte et sous Miri dans
/// Basalte.
static HEAP: ProcessHeap<{ heap_words(HEAP_BYTES) }> = ProcessHeap::new();

/// Lit le bloc de départ et retient la capacité `log`, s'il y en a une.
/// Aucun appel au noyau : le bloc est une page projetée par `init`. Un
/// bloc illisible laisse le processus sans journal (sa sortie est perdue),
/// jamais en panique.
///
/// # Safety
///
/// Le processus est un service lancé par `init`, `word` est le mot reçu
/// en `rdi` par `_start`, et l'appel précède tout autre de ce module.
pub unsafe fn start(word: u64) {
    // SAFETY: par le contrat de la fonction, `init` a projeté le bloc de
    // départ en lecture seule à l'adresse que `word` désigne.
    if let Ok(block) = unsafe { start_block(word) }
        && let Some(log) = block.handle(Cap::Log)
    {
        LOG.store(u64::from(log), Ordering::Relaxed);
    }
}

/// Pourquoi un texte n'est pas allé au journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogError {
    /// Le processus n'a pas de capacité `log` : rien n'est écrit.
    NoLog,
    /// Le noyau a refusé une ligne pour une autre raison que le débit.
    Kernel(Error),
}

/// Écrit `text` au journal du noyau, découpé en lignes ([`next_piece`]),
/// et rend le nombre d'octets couverts (tout le texte, sauf erreur).
///
/// Capacité : `log` du bloc de départ (droit `WRITE`), appel `log_write`.
/// Une ligne refusée pour le débit (`Busy`) est perdue et comptée par le
/// noyau, qui le dit avant la ligne suivante : elle compte comme écrite,
/// pour qu'un programme bavard ne meure pas de son journal.
pub fn write_log(text: &[u8]) -> Result<usize, LogError> {
    let log = LOG.load(Ordering::Relaxed);
    if log == 0 {
        return Err(LogError::NoLog);
    }
    let mut rest = text;
    while !rest.is_empty() {
        let piece = next_piece(rest);
        let line = rest.get(..piece.send).unwrap_or(rest);
        match basalte_sys::log_write(log, line) {
            Ok(()) | Err(Error::Busy) => {}
            Err(error) => return Err(LogError::Kernel(error)),
        }
        rest = rest.get(piece.consumed..).unwrap_or(&[]);
    }
    Ok(text.len())
}

/// Termine le processus avec `code` (les 32 bits de l'entier, tels quels).
/// Capacité : aucune (`process_exit` vise le processus appelant).
pub fn exit(code: i32) -> ! {
    basalte_sys::process_exit(u64::from(code.cast_unsigned()))
}

/// Fin anormale (`abort`, panique en `panic = abort`) : code
/// `EXIT_PANIC`, que le noyau et `init` reconnaissent. Capacité : aucune.
pub fn abort() -> ! {
    basalte_sys::process_exit(EXIT_PANIC)
}

/// Un mot de `rdrand`, s'il existe sur ce processeur. Aucun appel au
/// noyau, aucune capacité.
pub fn hardware_random() -> Option<u64> {
    basalte_sys::hardware_random()
}

/// Compteur de cycles (`rdtsc`) : pas une source d'aléa. Aucun appel au
/// noyau, aucune capacité.
pub fn cycle_counter() -> u64 {
    basalte_sys::cycle_counter()
}

/// Genre d'horloge de `clock_now` : nanosecondes depuis l'entrée du noyau.
const CLOCK_MONOTONIC: u64 = 0;
/// Genre d'horloge de `clock_now` : nanosecondes depuis le 1ᵉʳ janvier
/// 1970 (UTC), si le chargeur a transmis l'heure au noyau.
const CLOCK_UTC: u64 = 1;

/// Plus grande lecture de l'horloge monotone rendue jusqu'ici : la valeur
/// rendue si le noyau refusait une lecture, pour que `Instant` ne recule
/// jamais.
static MONOTONIC: AtomicU64 = AtomicU64::new(0);

/// Nanosecondes de l'horloge monotone (depuis l'entrée du noyau), jamais
/// en recul. Capacité : aucune (`clock_now(Monotonic)`). Un refus du
/// noyau, qui n'arrive pas pour ce genre, rend la dernière lecture.
pub fn monotonic_ns() -> u64 {
    match basalte_sys::clock_now(CLOCK_MONOTONIC) {
        Ok(now) => MONOTONIC.fetch_max(now, Ordering::Relaxed).max(now),
        Err(_) => MONOTONIC.load(Ordering::Relaxed),
    }
}

/// Nanosecondes depuis le 1ᵉʳ janvier 1970 (UTC), ou `None` si le noyau
/// n'a pas l'heure (`NotSupported` : le chargeur ne l'a pas transmise).
/// Capacité : aucune (`clock_now(Utc)`).
pub fn utc_ns() -> Option<u64> {
    basalte_sys::clock_now(CLOCK_UTC).ok()
}

/// Mot d'attente du fil qui dort : personne ne le réveille, seule
/// l'échéance de `futex_wait` met fin à l'attente.
static SLEEP_WORD: AtomicU32 = AtomicU32::new(0);

/// Endort le fil au moins `duration` (horloge monotone ; le noyau réveille
/// au battement de sa minuterie, donc jusqu'à un battement de plus).
/// Capacité : aucune — `futex_wait` sur un mot du processus, avec une
/// échéance absolue. Un réveil avant l'échéance relance l'attente ; un
/// refus du noyau autre que l'échéance (aucun n'est attendu) fait céder le
/// cœur (`thread_yield`) jusqu'à l'échéance : jamais de panique, jamais de
/// retour avant l'heure.
pub fn sleep(duration: Duration) {
    let until = deadline(monotonic_ns(), duration);
    while monotonic_ns() < until {
        match basalte_sys::futex_wait(&SLEEP_WORD, 0, until) {
            Ok(()) | Err(Error::TimedOut | Error::WouldBlock) => {}
            Err(_) => basalte_sys::thread_yield(),
        }
    }
}

/// Cède le cœur. Capacité : aucune (`thread_yield`).
pub fn yield_now() {
    basalte_sys::thread_yield();
}

/// Alloue sur le tas de `std`. Capacités : `memory_create` débite le
/// compte du processus, `memory_map` emploie la poignée du processus
/// lui-même (`INIT_SELF`, droit `MAP`). Un refus du noyau (quota épuisé)
/// rend un pointeur nul, jamais une panique.
///
/// # Safety
///
/// Celle de [`GlobalAlloc::alloc`].
pub unsafe fn alloc(layout: Layout) -> *mut u8 {
    // SAFETY: contrat de `GlobalAlloc::alloc`, transmis tel quel.
    unsafe { HEAP.alloc(layout) }
}

/// Rend un bloc au tas de `std`. Aucun appel au noyau : les tranches ne
/// sont jamais rendues, un bloc libéré ressert.
///
/// # Safety
///
/// Celle de [`GlobalAlloc::dealloc`] : `block` vient de [`alloc`] avec le
/// même `layout`.
pub unsafe fn dealloc(block: *mut u8, layout: Layout) {
    // SAFETY: contrat de `GlobalAlloc::dealloc`, transmis tel quel.
    unsafe { HEAP.dealloc(block, layout) }
}
