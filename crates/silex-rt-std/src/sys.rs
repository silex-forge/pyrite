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
use core::cell::{Cell, UnsafeCell};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;

use ardoise_proto::{DATA_MAX, LABEL, Link, Words};
use basalte_abi::BUFFER_DATA;
use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::start::{Cap, StartWord, start_block};
use basalte_sys::{EXIT_PANIC, Error, LOG_LINE_MAX, message_info};

use crate::fs::{Files, FsError};
use crate::line::{LINE_MAX, LineBuffer};
use crate::threads::{Layout as SlotLayout, Owned, START_RECORD, Slots};
use crate::time::{deadline, wait_deadline, woken};
use crate::tls::{PHDR_BYTES, Template};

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
/// messages du fil appelant (réalisation de `ardoise-rt`, recopiée
/// au-dessus de ce `basalte-sys` comme Ardoise le prévoit pour les autres
/// dépôts).
///
/// Chaque fil a son tampon (celui du mot de départ pour le fil initial,
/// une page de sa place pour les autres, voir [`thread_spawn`]) : un
/// `KernelLink` n'est jamais passé d'un fil à l'autre (il n'est pas
/// `Send`).
#[derive(Clone, Copy, Debug)]
pub struct KernelLink {
    endpoint: u64,
    messages: u64,
    _not_send: core::marker::PhantomData<*const ()>,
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
            // fil appelant, projetée en lecture et écriture pour la vie du
            // fil (par `init` pour le fil initial, par `thread_spawn` pour
            // les autres) ; le noyau ne la lit que pendant un appel de ce
            // fil, et aucun autre fil ne l'emploie.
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
    let messages = match THREAD_MESSAGES.get() {
        0 => MESSAGES.load(Ordering::Relaxed),
        own => own,
    };
    if endpoint == 0 || messages == 0 {
        return Err(FsError::NoService);
    }
    Ok(Files::new(KernelLink {
        endpoint,
        messages,
        _not_send: core::marker::PhantomData,
    }))
}

/// Page du tampon de messages d'un fil créé par [`thread_spawn`] ; 0 pour
/// le fil initial (dont le tampon est [`MESSAGES`]).
#[thread_local]
static THREAD_MESSAGES: Cell<u64> = Cell::new(0);

/// Attend sur `word` tant qu'il vaut `expected`, au plus `timeout` ; faux
/// seulement si l'échéance est passée (réveil possiblement fallacieux
/// sinon : `std` relit son mot). Capacité : aucune (`futex_wait` sur un
/// mot du processus, échéance absolue de l'horloge monotone, lue seulement
/// s'il y a une durée). Un refus du noyau rend vrai, jamais une panique.
pub fn futex_wait(word: &AtomicU32, expected: u32, timeout: Option<Duration>) -> bool {
    let now = if timeout.is_some() { monotonic_ns() } else { 0 };
    let result = basalte_sys::futex_wait(word, expected, wait_deadline(now, timeout));
    woken(result, |e| matches!(e, Error::TimedOut))
}

/// Réveille un fil qui attend sur `word` ; vrai s'il y en avait un.
/// Capacité : aucune (`futex_wake`).
pub fn futex_wake(word: &AtomicU32) -> bool {
    basalte_sys::futex_wake(word, 1).is_ok_and(|n| n > 0)
}

/// Réveille tous les fils qui attendent sur `word` (le noyau en réveille
/// au plus `FUTEX_STEP` par appel ; `basalte-sys` recommence). Capacité :
/// aucune (`futex_wake`).
pub fn futex_wake_all(word: &AtomicU32) {
    let _ = basalte_sys::futex_wake(word, u64::MAX);
}

/// Erreur du noyau, telle que `basalte-sys` la rend.
pub use basalte_sys::Error as KernelError;

/// Pourquoi un fil n'a pas été créé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadError {
    /// Toutes les places sont prises.
    TooMany,
    /// La pile demandée ne tient pas dans une place.
    StackTooLarge,
    /// Le noyau a refusé (quota épuisé : `QuotaExceeded`).
    Kernel(Error),
}

/// Plus grande pile qu'un fil peut demander.
#[must_use]
pub fn max_stack() -> usize {
    let block = image().map_or(0, |i| i.template.block_size());
    usize::try_from(SlotLayout::max_stack(block)).unwrap_or(usize::MAX)
}

/// Ce que l'exécutable apporte à chaque fil : le modèle des variables
/// locales et le lieu de `.eh_frame_hdr` (que le fil initial a dans son
/// bloc de contrôle, posé par le chargeur de Basalte).
#[derive(Clone, Copy, Debug)]
struct Image {
    template: Template,
    /// `.tdata` dans l'image chargée (donc relogée par le chargeur).
    tdata: u64,
    eh_frame: (u64, u64),
}

unsafe extern "C" {
    /// En-tête ELF de l'exécutable, au début de son premier segment
    /// (symbole défini par l'éditeur de liens) : l'adresse de chargement.
    static __ehdr_start: u8;
}

/// Adresse et taille de `.eh_frame_hdr` (tables du déroulement), que le
/// chargeur de Basalte met au bloc de contrôle du fil initial (`fs:8`,
/// `fs:16`) et que [`thread_spawn`] recopie dans celui de chaque fil ;
/// `None` sans `PT_TLS` (pas de bloc de contrôle) ou sans tables. Aucun
/// appel au noyau.
#[must_use]
pub fn eh_frame_hdr() -> Option<(u64, u64)> {
    image()
        .map(|i| i.eh_frame)
        .filter(|&(address, _)| address != 0)
}

/// Mot `offset` du bloc de contrôle du fil appelant (`fs:offset`).
///
/// # Safety
///
/// `FS` désigne un bloc de contrôle (l'exécutable a un `PT_TLS`).
unsafe fn tcb_word<const OFFSET: u64>() -> u64 {
    let value: u64;
    // SAFETY: par le contrat, `fs:OFFSET` est un mot du bloc de contrôle,
    // lisible ; rien n'est écrit.
    unsafe {
        core::arch::asm!(
            "mov {value}, qword ptr fs:[{offset}]",
            value = out(reg) value,
            offset = const OFFSET,
            options(nostack, readonly, preserves_flags),
        );
    }
    value
}

/// Le modèle des variables locales de l'exécutable, lu dans ses en-têtes
/// de programme (projetés avec le premier segment, quelques dizaines
/// d'octets relus à chaque création de fil) ; `None` sans `PT_TLS` sain.
/// Aucun appel au noyau.
fn image() -> Option<Image> {
    let base = (&raw const __ehdr_start) as u64;
    let at = |offset: u64, len: usize| -> Option<&'static [u8]> {
        let start = usize::try_from(base.checked_add(offset)?).ok()?;
        // SAFETY: l'en-tête ELF et les en-têtes de programme sont dans le
        // premier segment, projeté en lecture pour la vie du processus
        // (`PT_PHDR` dans `PT_LOAD`, vérifié par la porte) ; `len` est borné
        // par l'en-tête lui-même.
        Some(unsafe { core::slice::from_raw_parts(core::ptr::with_exposed_provenance(start), len) })
    };
    let header = at(0, 64)?;
    if header.get(..4)? != b"\x7fELF" {
        return None;
    }
    let phoff = u64::from_le_bytes(header.get(32..40)?.try_into().ok()?);
    let phnum = u16::from_le_bytes(header.get(56..58)?.try_into().ok()?);
    let phdrs = at(phoff, usize::from(phnum).checked_mul(PHDR_BYTES)?)?;
    let template = Template::from_program_headers(phdrs)?;
    let tdata = base.checked_add(template.vaddr)?;
    // SAFETY: l'exécutable a un `PT_TLS` : le chargeur a posé le bloc de
    // contrôle du fil initial, que chaque fil créé ici recopie.
    let eh_frame = unsafe { (tcb_word::<8>(), tcb_word::<16>()) };
    Some(Image {
        template,
        tdata,
        eh_frame,
    })
}

/// Les places des fils créés par [`thread_spawn`].
static THREADS: Slots = Slots::new();

/// Bit de la notification de fin d'un fil.
const END_BIT: u64 = 1;

/// Ce qu'un fil reçoit à son départ, au sommet de sa pile.
#[repr(C)]
struct Start {
    entry: extern "C" fn(u64),
    arg: u64,
    messages: u64,
}

const _: () = assert!(size_of::<Start>() as u64 <= START_RECORD);

/// Premier code d'un fil créé : `rsp` est le sommet de sa pile moins
/// [`START_RECORD`], aligné sur 16 par le noyau ; `call` en pousse 8, comme
/// l'attend l'ABI System V. `rdi` désigne son [`Start`].
#[unsafe(naked)]
extern "C" fn thread_trampoline() -> ! {
    core::arch::naked_asm!(
        "xor ebp, ebp",
        "call {run}",
        "ud2",
        run = sym thread_run,
    )
}

/// Suite du départ : retient le tampon de messages du fil, appelle
/// `entry(arg)`, puis termine le fil (`thread_exit`, aucune capacité). Le
/// noyau signale alors la notification de fin.
extern "C" fn thread_run(start: *const Start) -> ! {
    // SAFETY: `thread_spawn` a écrit ce `Start` au sommet de la pile de ce
    // fil, projetée en lecture et écriture, avant `thread_create` ; rien
    // d'autre ne l'écrit.
    let Start {
        entry,
        arg,
        messages,
    } = unsafe { start.read() };
    THREAD_MESSAGES.set(messages);
    entry(arg);
    basalte_sys::thread_exit()
}

/// Un fil créé par [`thread_spawn`]. Lâché sans [`Thread::join`], il est
/// détaché : sa place sera rendue par une création suivante, une fois le
/// fil fini.
#[derive(Debug)]
pub struct Thread {
    slot: Option<Owned<'static>>,
}

impl Thread {
    /// Attend la fin du fil, puis rend sa place (qui garde sa projection
    /// pour le fil suivant). Capacités : la notification de fin du fil
    /// (`wait`), `handle_close`. Un refus du noyau laisse la place tenue
    /// pour toujours (le fil pourrait tourner encore), jamais une panique.
    pub fn join(mut self) {
        let Some(mut slot) = self.slot.take() else {
            return;
        };
        let done = slot.held().done;
        loop {
            match basalte_sys::wait(done, u64::MAX) {
                Ok(bits) if bits & END_BIT != 0 => break,
                Ok(_) => {}
                // On ne sait pas si le fil a fini : la place reste tenue.
                Err(_) => return,
            }
        }
        retire(slot);
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        if let Some(slot) = self.slot.take() {
            slot.detach();
        }
    }
}

/// Le fil de la place a fini : ferme ses poignées (fil, notification de
/// fin) et libère la place, qui garde sa projection pour le fil suivant
/// (voir [`Slots::claim_for`]). Capacité : `handle_close`.
fn retire(mut slot: Owned<'static>) {
    let held = slot.held();
    for handle in [
        core::mem::take(&mut held.thread),
        core::mem::take(&mut held.done),
    ] {
        if handle != 0 {
            let _ = basalte_sys::handle_close(handle);
        }
    }
    slot.free();
}

/// Retire la projection de la place et ferme sa `Memory` ; faux si le
/// noyau refuse de la retirer (la place ne doit plus resservir).
/// Capacité : la poignée du processus lui-même (`INIT_SELF`) pour
/// `memory_unmap`, `handle_close`.
fn release_projection(slot: &mut Owned<'static>) -> bool {
    let held = slot.held();
    let self_process = u64::from(basalte_sys::INIT_SELF);
    while held.pages > 0 {
        match basalte_sys::memory_unmap(self_process, held.mapped, held.pages) {
            Ok(n) if n > 0 => {
                let n = n.min(held.pages);
                held.pages = held.pages.saturating_sub(n);
                held.mapped = held
                    .mapped
                    .saturating_add(n.saturating_mul(crate::threads::PAGE));
            }
            _ => return false,
        }
    }
    if held.memory != 0 {
        let _ = basalte_sys::handle_close(core::mem::take(&mut held.memory));
    }
    held.mapped = 0;
    true
}

/// Rend tout ce que la place tient (fil jamais créé, ou création
/// manquée) et la libère ; si la projection ne peut pas être retirée, la
/// place reste tenue pour toujours (jamais réemployée par-dessus).
fn dismantle(mut slot: Owned<'static>) {
    if !release_projection(&mut slot) {
        return;
    }
    retire(slot);
}

/// Rend les places des fils détachés qui ont fini. Capacité : leur
/// notification de fin (`wait` sans attendre).
fn reap_detached() {
    for index in 0..crate::threads::SLOTS {
        let Some(mut slot) = THREADS.take_detached(index) else {
            continue;
        };
        match basalte_sys::wait(slot.held().done, 0) {
            Ok(bits) if bits & END_BIT != 0 => retire(slot),
            _ => slot.detach(),
        }
    }
}

/// Crée un fil qui exécute `entry(arg)` sur une pile d'au moins `stack`
/// octets, puis se termine.
///
/// Le fil a sa place (voir [`crate::threads`]) : page de garde, pile, bloc
/// des variables locales disposé comme celui du fil initial (`FS` posé par
/// `thread_create`, comme le ferait `thread_set_tls`), tampon de messages.
/// Capacités : `memory_create` (au compte du processus), `memory_map` par
/// la poignée du processus lui-même (`INIT_SELF`, droit `MAP`),
/// `notification_create` (notification de fin), `thread_create` dans le
/// processus lui-même (droit `MANAGE`).
///
/// # Errors
///
/// [`ThreadError`] ; tout ce qui a été obtenu du noyau est alors rendu.
pub fn thread_spawn(
    stack: usize,
    entry: extern "C" fn(u64),
    arg: u64,
) -> Result<Thread, ThreadError> {
    reap_detached();
    let image = image();
    let block_bytes = image.map_or(0, |i| i.template.block_size());
    let stack = u64::try_from(stack).map_err(|_| ThreadError::StackTooLarge)?;
    let need = SlotLayout::new(0, stack, block_bytes)
        .ok_or(ThreadError::StackTooLarge)?
        .pages;
    let mut slot = THREADS.claim_for(need).ok_or(ThreadError::TooMany)?;
    match build(&mut slot, image, need, stack, entry, arg) {
        Ok(()) => Ok(Thread { slot: Some(slot) }),
        Err(why) => {
            dismantle(slot);
            Err(why)
        }
    }
}

/// Fait la projection neuve de la place : une `Memory` de
/// `layout.pages` pages, projetée juste au-dessus de la garde (par
/// tranches de `MAX_MAP_PAGES`), notée dans la place au fur et à mesure.
/// Capacités : `memory_create` (au compte du processus), `memory_map` par
/// la poignée du processus lui-même (`INIT_SELF`, droit `MAP`).
fn project(slot: &mut Owned<'static>, layout: &SlotLayout) -> Result<(), ThreadError> {
    let self_process = u64::from(basalte_sys::INIT_SELF);
    let memory = basalte_sys::memory_create(layout.pages).map_err(ThreadError::Kernel)?;
    slot.held().memory = memory;
    slot.held().mapped = layout.mapped;
    let page = crate::threads::PAGE;
    let mut mapped = 0;
    while mapped < layout.pages {
        let n = layout
            .pages
            .saturating_sub(mapped)
            .min(basalte_sys::MAX_MAP_PAGES);
        // Dans la place (bornée par `Layout::new`) : pas de débordement.
        let at = mapped
            .checked_mul(page)
            .and_then(|o| layout.mapped.checked_add(o))
            .ok_or(ThreadError::StackTooLarge)?;
        basalte_sys::memory_map(
            self_process,
            memory,
            at,
            mapped,
            n,
            basalte_sys::ACCESS_READ | basalte_sys::ACCESS_WRITE,
        )
        .map_err(ThreadError::Kernel)?;
        mapped = mapped.saturating_add(n);
        slot.held().pages = mapped;
    }

    Ok(())
}

/// Prépare la place et crée le fil ; ce qui est obtenu est noté dans la
/// place au fur et à mesure, pour que [`dismantle`] le rende en cas
/// d'échec.
fn build(
    slot: &mut Owned<'static>,
    image: Option<Image>,
    need: u64,
    stack: u64,
    entry: extern "C" fn(u64),
    arg: u64,
) -> Result<(), ThreadError> {
    let block_bytes = image.map_or(0, |i| i.template.block_size());
    let kept = *slot.held();
    let layout = if kept.memory != 0 && kept.pages >= need {
        // La projection du fil précédent de la place, telle quelle.
        SlotLayout::reuse(slot.index(), kept.pages, block_bytes)
            .ok_or(ThreadError::StackTooLarge)?
    } else {
        if !release_projection(slot) {
            return Err(ThreadError::Kernel(Error::BadState));
        }
        let layout =
            SlotLayout::new(slot.index(), stack, block_bytes).ok_or(ThreadError::StackTooLarge)?;
        project(slot, &layout)?;
        layout
    };
    let memory = slot.held().memory;
    let self_process = u64::from(basalte_sys::INIT_SELF);

    // Le bloc des variables locales : copie de `.tdata`, `.tbss` à zéro,
    // bloc de contrôle (comme le chargeur de Basalte pour le fil initial).
    let mut fs_base = 0;
    if let Some(image) = image {
        let len = usize::try_from(block_bytes).map_err(|_| ThreadError::StackTooLarge)?;
        let tdata_len = usize::try_from(image.template.file_size)
            .map_err(|_| ThreadError::Kernel(Error::InvalidArgument))?;
        let block_at =
            usize::try_from(layout.block).map_err(|_| ThreadError::Kernel(Error::BadAddress))?;
        let tdata_at =
            usize::try_from(image.tdata).map_err(|_| ThreadError::Kernel(Error::BadAddress))?;
        // SAFETY: le bloc est dans la projection de la place, en lecture
        // et écriture, à ce seul fil à venir (son prédécesseur a fini) ; `.tdata` est
        // dans l'image chargée, en lecture pour la vie du processus
        // (bornes lues dans un `PT_TLS` vérifié).
        let (block, tdata) = unsafe {
            (
                core::slice::from_raw_parts_mut(
                    core::ptr::with_exposed_provenance_mut::<u8>(block_at),
                    len,
                ),
                core::slice::from_raw_parts(
                    core::ptr::with_exposed_provenance::<u8>(tdata_at),
                    tdata_len,
                ),
            )
        };
        fs_base = image
            .template
            .write_block(block, layout.block, tdata, image.eh_frame)
            .ok_or(ThreadError::Kernel(Error::InvalidArgument))?;
    }

    let record = layout.stack_top.saturating_sub(START_RECORD);
    let address = |a: u64| usize::try_from(a).map_err(|_| ThreadError::Kernel(Error::BadAddress));
    // SAFETY: le sommet de la pile est dans la projection de la place (à
    // ce seul fil à venir), aligné sur 16 ; le fil ne le lira qu'après
    // `thread_create`.
    unsafe {
        core::ptr::with_exposed_provenance_mut::<Start>(address(record)?).write(Start {
            entry,
            arg,
            messages: layout.messages,
        });
    }

    let done = basalte_sys::notification_create().map_err(ThreadError::Kernel)?;
    slot.held().done = done;
    let narrow = |h: u64| {
        u32::try_from(h)
            .map(u64::from)
            .map_err(|_| ThreadError::Kernel(Error::InvalidHandle))
    };
    let spec = basalte_sys::ThreadSpec {
        version: basalte_sys::THREAD_SPEC_VERSION,
        entry: (thread_trampoline as extern "C" fn() -> !) as usize as u64,
        stack: record,
        fs_base,
        arg: record,
        handles: narrow(memory)? | narrow(done)? << 32,
        message_page: layout.message_page,
        end_bits: END_BIT,
    };
    let thread = basalte_sys::thread_create(self_process, &spec).map_err(ThreadError::Kernel)?;
    slot.held().thread = thread;
    Ok(())
}
