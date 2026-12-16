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
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;

use ardoise_proto::{DATA_MAX, LABEL, Link, Words};
use basalte_abi::BUFFER_DATA;
use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::start::{Cap, StartWord, start_block};
use basalte_sys::{EXIT_PANIC, Error, LOG_LINE_MAX, message_info};

use crate::fs::{Files, FsError};
use crate::line::{LINE_MAX, LineBuffer};
use crate::time::deadline;

// La découpe des lignes suit la borne du noyau.
const _: () = assert!(LINE_MAX as u64 == LOG_LINE_MAX);

/// Poignée de la capacité `log` du processus ; 0 tant qu'il n'en a pas
/// (les poignées d'un service commencent à 2).
static LOG: AtomicU64 = AtomicU64::new(0);

/// Poignée d'appel vers le service de fichiers (la première capacité
/// `endpoint:` du manifeste) ; 0 sans elle.
static FS_ENDPOINT: AtomicU64 = AtomicU64::new(0);

/// Adresse de la page du tampon de messages du fil initial (mot de
/// départ) ; 0 sans elle.
static MESSAGES: AtomicU64 = AtomicU64::new(0);

/// Borne du tas de `std` : 1 Gio d'adresses, pris par tranches de 2 Mio à
/// la demande. Provisoire : la conception (É4, 4) vise 64 Gio d'adresses
/// réservées, qu'attend l'exigence amont A2 (projections fusionnées).
pub const HEAP_BYTES: usize = 1 << 30;

/// Le tas de `std` (`System`) : celui de `basalte-sys`, borné, dont la
/// logique (`basalte-heap`) est essayée sur l'hôte et sous Miri dans
/// Basalte.
static HEAP: ProcessHeap<{ heap_words(HEAP_BYTES) }> = ProcessHeap::new();

/// Lit le bloc de départ et retient la capacité `log` et la première
/// capacité `endpoint:` (le service de fichiers), s'il y en a, et la page
/// du tampon de messages du fil initial. Aucun appel au noyau : le bloc
/// est une page projetée par `init`. Un bloc illisible laisse le
/// processus sans journal (sa sortie est perdue) et sans fichiers, jamais
/// en panique.
///
/// # Safety
///
/// Le processus est un service lancé par `init`, `word` est le mot reçu
/// en `rdi` par `_start`, et l'appel précède tout autre de ce module.
pub unsafe fn start(word: u64) {
    // SAFETY: par le contrat de la fonction, `init` a projeté le bloc de
    // départ en lecture seule à l'adresse que `word` désigne.
    let Ok(block) = (unsafe { start_block(word) }) else {
        return;
    };
    if let Some(log) = block.handle(Cap::Log) {
        LOG.store(u64::from(log), Ordering::Relaxed);
    }
    let files = block
        .find(|cap| matches!(cap, Cap::Endpoint(_)))
        .and_then(|grant| grant.handle);
    if let Some(endpoint) = files {
        FS_ENDPOINT.store(u64::from(endpoint), Ordering::Relaxed);
        MESSAGES.store(StartWord::decode(word).messages, Ordering::Relaxed);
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

/// Un flux de sortie de `std`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// `stdout`.
    Out,
    /// `stderr`.
    Err,
}

/// La ligne en cours d'un flux, sous un verrou à attente active : les
/// écritures de `std` sont déjà sérialisées par ses propres verrous, celui-ci
/// ne protège que la fin du processus qui vide les deux flux.
struct PendingLine {
    busy: AtomicBool,
    line: UnsafeCell<LineBuffer>,
}

// SAFETY: `line` n'est touchée que sous `busy` (prise par `compare_exchange`
// en `Acquire`, rendue en `Release`).
unsafe impl Sync for PendingLine {}

impl PendingLine {
    const fn new() -> Self {
        Self {
            busy: AtomicBool::new(false),
            line: UnsafeCell::new(LineBuffer::new()),
        }
    }

    /// `work` sur la ligne, verrou pris ; `None` si `wait` est faux et que
    /// le verrou est tenu (fin du processus : jamais bloquer).
    fn with<R>(&self, wait: bool, work: impl FnOnce(&mut LineBuffer) -> R) -> Option<R> {
        while self
            .busy
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            if !wait {
                return None;
            }
            basalte_sys::thread_yield();
        }
        // SAFETY: le verrou est à nous jusqu'au `store` ci-dessous ; `work`
        // ne rappelle pas ce module.
        let result = work(unsafe { &mut *self.line.get() });
        self.busy.store(false, Ordering::Release);
        Some(result)
    }
}

static PENDING_OUT: PendingLine = PendingLine::new();
static PENDING_ERR: PendingLine = PendingLine::new();

fn pending(stream: Stream) -> &'static PendingLine {
    match stream {
        Stream::Out => &PENDING_OUT,
        Stream::Err => &PENDING_ERR,
    }
}

/// Envoie une ligne finie au journal. Capacité : `log` du bloc de départ
/// (droit `WRITE`), appel `log_write`. Une ligne refusée pour le débit
/// (`Busy`) est perdue et comptée par le noyau, qui le dit avant la ligne
/// suivante : elle compte comme écrite, pour qu'un programme bavard ne
/// meure pas de son journal. Une ligne vide part comme un seul saut, que
/// le noyau retire.
fn send_line(log: u64, line: &[u8]) -> Result<(), LogError> {
    let line = if line.is_empty() {
        b"\n".as_slice()
    } else {
        line
    };
    match basalte_sys::log_write(log, line) {
        Ok(()) | Err(Error::Busy) => Ok(()),
        Err(error) => Err(LogError::Kernel(error)),
    }
}

/// Écrit `text` sur `stream` : les lignes finies vont au journal du noyau
/// (une par appel `log_write`), un reste sans saut attend la suite
/// ([`LineBuffer`]) ; rend le nombre d'octets couverts (tout le texte, sauf
/// erreur). Capacité : celle de `send_line`.
pub fn write_log(stream: Stream, text: &[u8]) -> Result<usize, LogError> {
    let log = LOG.load(Ordering::Relaxed);
    if log == 0 {
        return Err(LogError::NoLog);
    }
    let pushed = pending(stream).with(true, |line| {
        line.push(text, &mut |piece: &[u8]| send_line(log, piece))
    });
    match pushed {
        Some(Err(error)) => Err(error),
        _ => Ok(text.len()),
    }
}

/// Envoie au journal le reste sans saut de `stream`. Capacité : celle de
/// `send_line`.
pub fn flush_log(stream: Stream) -> Result<(), LogError> {
    flush(stream, true)
}

fn flush(stream: Stream, wait: bool) -> Result<(), LogError> {
    let log = LOG.load(Ordering::Relaxed);
    if log == 0 {
        return Err(LogError::NoLog);
    }
    pending(stream)
        .with(wait, |line| {
            line.flush(&mut |piece: &[u8]| send_line(log, piece))
        })
        .unwrap_or(Ok(()))
}

/// Fin du processus : les restes des deux flux, sans attendre un verrou
/// tenu (un reste alors perdu plutôt qu'un processus qui ne finit pas).
fn flush_all() {
    let _ = flush(Stream::Out, false);
    let _ = flush(Stream::Err, false);
}

/// Termine le processus avec `code` (les 32 bits de l'entier, tels quels),
/// après avoir vidé les restes de `stdout` et `stderr` au journal.
/// Capacité : aucune (`process_exit` vise le processus appelant).
pub fn exit(code: i32) -> ! {
    flush_all();
    basalte_sys::process_exit(u64::from(code.cast_unsigned()))
}

/// Fin anormale (`abort`, panique en `panic = abort`) : code
/// `EXIT_PANIC`, que le noyau et `init` reconnaissent. Capacité : aucune.
pub fn abort() -> ! {
    flush_all();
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

/// Taille d'une page.
const PAGE: u64 = 4096;

/// L'appel au service de fichiers, par le noyau : `call` sur la poignée
/// d'appel du manifeste, étiquette `SFS1`, données dans le tampon de
/// messages du fil initial (réalisation de `ardoise-rt`, recopiée au-dessus
/// de ce `basalte-sys` comme Ardoise le prévoit pour les autres dépôts).
///
/// Un seul fil en 0.3.0 : le tampon n'est jamais partagé. Avec les fils
/// (jalon 4.3), chacun prendra le sien.
#[derive(Clone, Copy, Debug)]
pub struct KernelLink {
    endpoint: u64,
    messages: u64,
}

impl KernelLink {
    /// Adresse de l'octet `offset` des données du tampon, s'il est dans la
    /// page.
    fn data(&self, offset: usize) -> Option<*mut u8> {
        let offset = BUFFER_DATA.checked_add(u64::try_from(offset).ok()?)?;
        if offset >= PAGE {
            return None;
        }
        let address = usize::try_from(self.messages.checked_add(offset)?).ok()?;
        Some(core::ptr::with_exposed_provenance_mut(address))
    }
}

impl Link for KernelLink {
    type Error = Error;

    /// Capacité : la poignée d'appel `endpoint:` du manifeste (droit
    /// `SEND`), appel `call` ; le tampon de messages du fil.
    fn call(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize), Error> {
        let data = data.get(..data.len().min(DATA_MAX)).unwrap_or(&[]);
        for (offset, byte) in data.iter().enumerate() {
            let address = self.data(offset).ok_or(Error::InvalidArgument)?;
            // SAFETY: l'octet est dans la page du tampon de messages du
            // fil, projetée en lecture et écriture par `init` pour la vie
            // du processus (mot de départ) ; le noyau ne la lit que
            // pendant un appel de ce fil, qui est le seul.
            unsafe { address.write_volatile(*byte) };
        }
        let len = u64::try_from(data.len()).unwrap_or(0);
        let answer = basalte_sys::call(self.endpoint, message_info(len, 0, LABEL, false), words)?;
        let got = usize::try_from(answer.info & 0x1FF).map_or(DATA_MAX, |n| n.min(DATA_MAX));
        for (offset, byte) in reply.iter_mut().take(got).enumerate() {
            let address = self.data(offset).ok_or(Error::InvalidArgument)?;
            // SAFETY: comme l'écriture ci-dessus ; le noyau a fini d'y
            // écrire la réponse avant le retour de `call`.
            *byte = unsafe { address.read_volatile() };
        }
        Ok((answer.words, got))
    }
}

/// Les fichiers du processus, sur le service que le manifeste lui donne.
///
/// # Errors
///
/// [`FsError::NoService`] si le manifeste ne lui donne aucune capacité
/// `endpoint:` (ou pas de tampon de messages).
pub fn files() -> Result<Files<KernelLink>, FsError> {
    let endpoint = FS_ENDPOINT.load(Ordering::Relaxed);
    let messages = MESSAGES.load(Ordering::Relaxed);
    if endpoint == 0 || messages == 0 {
        return Err(FsError::NoService);
    }
    Ok(Files::new(KernelLink { endpoint, messages }))
}
