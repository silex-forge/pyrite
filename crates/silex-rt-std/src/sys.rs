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
use basalte_abi::{BUFFER_ACCEPT, BUFFER_DATA, BUFFER_HANDLES};
use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::start::{Cap, Launch, StartWord, launch_block, start_block};
use basalte_sys::{EXIT_PANIC, Error, LOG_LINE_MAX, message_info};

use crate::fs::{Files, FsError, ServicePath};
use crate::line::{LINE_MAX, LineBuffer};
use crate::namespace::{Namespace, Prefix};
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

/// Poignée de l'image de démarrage (`boot-image`, ou nommée `boot`) ; 0
/// sans elle.
static BOOT: AtomicU64 = AtomicU64::new(0);

/// Une valeur posée une fois par [`start`], avant tout autre fil, puis
/// seulement lue.
struct SetOnce<T>(UnsafeCell<Option<T>>);

// SAFETY: écrite une fois par `start` (fil initial, avant `main` et tout
// autre fil), lue ensuite seulement.
unsafe impl<T: Sync> Sync for SetOnce<T> {}

impl<T> SetOnce<T> {
    const fn new() -> Self {
        Self(UnsafeCell::new(None))
    }

    /// # Safety
    ///
    /// Appelé par `start` seulement, avant tout autre accès.
    unsafe fn set(&self, value: T) {
        // SAFETY: par le contrat, personne ne lit encore.
        unsafe { *self.0.get() = Some(value) };
    }

    fn get(&self) -> Option<&T> {
        // SAFETY: plus aucune écriture après `start` (voir `Sync`).
        unsafe { (*self.0.get()).as_ref() }
    }
}

/// Le bloc de lancement (arguments, environnement, dossier, poignées
/// nommées), projeté en lecture pour la vie du processus.
static LAUNCH: SetOnce<Launch<'static>> = SetOnce::new();

/// L'espace de noms du processus : la racine (service de fichiers) et les
/// entrées de son bloc de lancement ; fixé par [`start`].
static NAMESPACE: SetOnce<Namespace> = SetOnce::new();

/// Le lanceur permet de transmettre l'espace de noms (drapeau
/// `NAMESPACE_INHERIT` du bloc de lancement).
static NAMESPACE_INHERIT: AtomicBool = AtomicBool::new(false);

/// Capacités `endpoint:` du bloc de départ (service lancé par `init`),
/// dans son ordre ; 0 au-delà.
static ENDPOINTS: SetOnce<[u64; MAX_ENDPOINTS]> = SetOnce::new();

/// Capacités `endpoint:` retenues, au plus.
const MAX_ENDPOINTS: usize = 8;

/// Mods pipes et lancement.
mod pipes;
pub mod spawn;
pub use pipes::{PipeEnd, PipeError};

/// Les flux standard de ce processus quand son lanceur les a reliés à un
/// tuyau (poignées nommées `stdin`, `stdout`, `stderr` et leurs
/// `.data`, `.room`), ou les a fermés (`stdout.null`, `stderr.null`).
static STDIN_PIPE: SetOnce<PipeEnd> = SetOnce::new();
static STDOUT_PIPE: SetOnce<PipeEnd> = SetOnce::new();
static STDERR_PIPE: SetOnce<PipeEnd> = SetOnce::new();
static STDOUT_NULL: AtomicBool = AtomicBool::new(false);
static STDERR_NULL: AtomicBool = AtomicBool::new(false);
/// Les tuyaux `stdin` et `stdout` ont été pris par [`take_stdio`] : la
/// sortie standard va alors à la sortie d'erreur, l'entrée est vide.
static STDIO_TAKEN: AtomicBool = AtomicBool::new(false);

/// Borne du tas de `std` : 1 Gio d'adresses, pris par tranches de 2 Mio à
/// la demande. Provisoire : la conception (É4, 4) vise 64 Gio d'adresses
/// réservées, qu'attend l'exigence amont A2 (projections fusionnées).
pub const HEAP_BYTES: usize = 1 << 30;

/// Le tas de `std` (`System`) : celui de `basalte-sys`, borné, dont la
/// logique (`basalte-heap`) est essayée sur l'hôte et sous Miri dans
/// Basalte.
static HEAP: ProcessHeap<{ heap_words(HEAP_BYTES) }> = ProcessHeap::new();

/// Lit le bloc de départ (service lancé par `init`) et le bloc de
/// lancement (programme lancé par un autre, `basalte_sys::spawn`), et
/// retient :
///
/// - le journal : capacité `log`, sinon la poignée nommée `log` ;
/// - le service de fichiers : première capacité `endpoint:`, sinon la
///   poignée nommée `fs` ; l'espace de noms : cette racine, puis les
///   entrées du bloc de lancement (version 2 ; une entrée `/` remplace la
///   racine ; une entrée invalide est ignorée) ;
/// - l'image de démarrage : capacité `boot-image`, sinon nommée `boot` ;
/// - la page du tampon de messages du fil initial ;
/// - arguments, environnement, dossier courant ;
/// - les flux standard reliés à des tuyaux (projetés ici).
///
/// `thread_name` écrit le nom du fil courant dans le tampon donné et rend
/// sa longueur (`std` le connaît, pas cette crate) ; le relais de faute
/// s'en sert pour dire quel fil a débordé.
///
/// Pose enfin le relais de faute du fil initial. Les blocs sont des pages
/// projetées par le lanceur ; un bloc illisible laisse le processus sans
/// ce qu'il porterait, jamais en panique.
///
/// # Safety
///
/// `word` est le mot reçu en `rdi` par `_start` d'un processus chargé par
/// `init` ou par `basalte_sys::spawn`, et l'appel précède tout autre de ce
/// module (fil initial seul).
pub unsafe fn start(word: u64, thread_name: fn(&mut [u8]) -> usize) {
    // SAFETY: fil initial, avant tout autre accès (contrat de `start`).
    unsafe { THREAD_NAME.set(thread_name) };
    MESSAGES.store(StartWord::decode(word).messages, Ordering::Relaxed);
    // SAFETY: par le contrat de la fonction, le lanceur a projeté le bloc
    // de départ, et le bloc de lancement s'il l'annonce, en lecture seule.
    let block = unsafe { start_block(word) }.ok();
    // SAFETY: idem.
    let launch = unsafe { launch_block(word) }.ok();
    let named = |name: &str| launch.as_ref().and_then(|l| l.handle(name)).map(u64::from);
    let from_block = |cap: Cap| block.as_ref().and_then(|b| b.handle(cap)).map(u64::from);
    if let Some(log) = from_block(Cap::Log).or_else(|| named("log")) {
        LOG.store(log, Ordering::Relaxed);
    }
    let endpoint = block
        .as_ref()
        .and_then(|b| b.find(|cap| matches!(cap, Cap::Endpoint(_))))
        .and_then(|grant| grant.handle)
        .map(u64::from)
        .or_else(|| named("fs"));
    if let Some(endpoint) = endpoint {
        FS_ENDPOINT.store(endpoint, Ordering::Relaxed);
    }
    let mut namespace = Namespace::with_root(endpoint.unwrap_or(0));
    if let Some(launch) = launch.as_ref() {
        for (prefix, handle) in launch.namespace() {
            let _ = namespace.mount(prefix.as_bytes(), u64::from(handle));
        }
        NAMESPACE_INHERIT.store(launch.inherits(), Ordering::Relaxed);
    }
    let mut endpoints = [0; MAX_ENDPOINTS];
    if let Some(block) = block.as_ref() {
        let found = block
            .grants()
            .iter()
            .filter(|g| matches!(g.cap, Cap::Endpoint(_)))
            .filter_map(|g| g.handle);
        for (slot, handle) in endpoints.iter_mut().zip(found) {
            *slot = u64::from(handle);
        }
    }
    // SAFETY: fil initial, avant tout autre accès (contrat de `start`).
    unsafe { ENDPOINTS.set(endpoints) };
    if namespace.root() != 0 {
        FS_ENDPOINT.store(namespace.root(), Ordering::Relaxed);
    }
    // SAFETY: fil initial, avant tout autre accès (contrat de `start`).
    unsafe { NAMESPACE.set(namespace) };
    if let Some(boot) = from_block(Cap::BootImage).or_else(|| named("boot")) {
        BOOT.store(boot, Ordering::Relaxed);
    }
    let pipe = |name: &str, writer: bool| {
        let data = alloc_name(name, ".data");
        let room = alloc_name(name, ".room");
        let (memory, data, room) = (named(name)?, named(data.as_str()?)?, named(room.as_str()?)?);
        PipeEnd::adopt(memory, data, room, writer).ok()
    };
    // SAFETY: fil initial, avant tout autre accès (contrat de `start`).
    unsafe {
        if let Some(end) = pipe("stdin", false) {
            STDIN_PIPE.set(end);
        }
        if let Some(end) = pipe("stdout", true) {
            STDOUT_PIPE.set(end);
        }
        if let Some(end) = pipe("stderr", true) {
            STDERR_PIPE.set(end);
        }
    }
    STDOUT_NULL.store(named("stdout.null").is_some(), Ordering::Relaxed);
    STDERR_NULL.store(named("stderr.null").is_some(), Ordering::Relaxed);
    if let Some(launch) = launch {
        // SAFETY: idem.
        unsafe { LAUNCH.set(launch) };
    }
    // SAFETY: fil initial ; sa pile de secours n'est qu'à lui.
    unsafe { set_main_fault_relay() };
}

/// Un nom de poignée composé (`stdout` + `.data`), sans allocation.
#[derive(Clone, Copy)]
struct ShortName {
    bytes: [u8; 32],
    len: usize,
}

impl ShortName {
    fn as_str(&self) -> Option<&str> {
        core::str::from_utf8(self.bytes.get(..self.len)?).ok()
    }
}

fn alloc_name(base: &str, suffix: &str) -> ShortName {
    let mut name = ShortName {
        bytes: [0; 32],
        len: 0,
    };
    for &b in base.as_bytes().iter().chain(suffix.as_bytes()) {
        if let Some(slot) = name.bytes.get_mut(name.len) {
            *slot = b;
            name.len = name.len.saturating_add(1);
        }
    }
    name
}

/// Arguments du programme (le premier : son nom) ; aucun pour un service
/// lancé par `init`.
pub fn args() -> impl Iterator<Item = &'static str> {
    LAUNCH.get().into_iter().flat_map(Launch::args)
}

/// Environnement reçu au lancement.
pub fn env() -> impl Iterator<Item = (&'static str, &'static str)> {
    LAUNCH.get().into_iter().flat_map(Launch::env)
}

/// Dossier courant reçu au lancement, `/` sans bloc de lancement (ou
/// avec un dossier vide).
#[must_use]
pub fn cwd() -> &'static str {
    LAUNCH
        .get()
        .map(Launch::cwd)
        .filter(|cwd| !cwd.is_empty())
        .unwrap_or("/")
}

/// La poignée nommée `name` du bloc de lancement.
#[must_use]
pub fn named_handle(name: &str) -> Option<u64> {
    LAUNCH.get()?.handle(name).map(u64::from)
}

/// Droit `DUPLICATE` de Basalte : sans lui, une poignée ne se donne pas.
const DUPLICATE: u64 = 64;

/// Poignées que `std` donne par défaut à un enfant, avec les droits que
/// ce processus tient : le journal (`log`) et le service de fichiers
/// (`fs`), s'il les a et peut les donner (droit `DUPLICATE` ; `init` ne
/// le donne pas aujourd'hui, exigence A22). Poignée 0 sinon. Capacité :
/// `handle_info` de chacune.
#[must_use]
pub fn inherited() -> [(&'static str, u64, u64); 2] {
    let grantable = |handle: u64| {
        let rights = spawn::rights_of(handle).unwrap_or(0);
        if handle != 0 && rights & DUPLICATE != 0 {
            (handle, rights)
        } else {
            (0, 0)
        }
    };
    let (log, log_rights) = grantable(LOG.load(Ordering::Relaxed));
    let (fs, fs_rights) = grantable(FS_ENDPOINT.load(Ordering::Relaxed));
    [("log", log, log_rights), ("fs", fs, fs_rights)]
}

/// Les capacités `endpoint:` du manifeste de ce service, dans l'ordre du
/// bloc de départ (vide pour un programme lancé par un autre). Aucun
/// appel au noyau.
pub fn endpoints() -> impl Iterator<Item = u64> {
    ENDPOINTS
        .get()
        .copied()
        .unwrap_or([0; MAX_ENDPOINTS])
        .into_iter()
        .filter(|&h| h != 0)
}

/// Entrées de l'espace de noms qu'un enfant reçoit par défaut : toutes
/// celles de ce processus que son lanceur lui permet de transmettre
/// (`NAMESPACE_INHERIT`) et qu'il peut donner (droit `DUPLICATE`), avec
/// ses droits. Capacité : `handle_info` de chacune.
pub fn inherited_mounts() -> impl Iterator<Item = (Prefix, u64, u64)> {
    let inherit = NAMESPACE_INHERIT.load(Ordering::Relaxed);
    namespace()
        .entries()
        .filter(move |_| inherit)
        .filter_map(|(prefix, handle)| {
            let rights = spawn::rights_of(handle).unwrap_or(0);
            (rights & DUPLICATE != 0).then_some((prefix, handle, rights))
        })
}

/// Vrai si la sortie `stream` de ce processus va au journal et qu'un
/// enfant peut recevoir ce journal : il y écrit alors lui-même. Sinon
/// `std` relaie la sortie de l'enfant par un tuyau.
#[must_use]
pub fn child_can_share(stream: Stream) -> bool {
    matches!(sink(stream), Sink::Log) && inherited()[0].1 != 0
}

/// Identifiant de ce processus, donné par le noyau (croissant, jamais
/// réutilisé) ; 0 si le noyau refuse. Capacité : la poignée du processus
/// sur lui-même (`process_status`, page `PROCESS_STATUS_ID`).
#[must_use]
pub fn process_id() -> u64 {
    basalte_sys::process_id(u64::from(basalte_sys::INIT_SELF)).unwrap_or(0)
}

/// Cœurs qui servent des fils. Capacité : aucune (`system_info`).
#[must_use]
pub fn cpu_count() -> Option<u64> {
    basalte_sys::cpu_count().ok().filter(|&n| n > 0)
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

/// Où va un flux de sortie.
#[derive(Clone, Copy, Debug)]
enum Sink {
    Log,
    Pipe(&'static PipeEnd),
    Null,
}

fn sink(stream: Stream) -> Sink {
    let stream = match stream {
        Stream::Out if STDIO_TAKEN.load(Ordering::Relaxed) => Stream::Err,
        other => other,
    };
    let (pipe, null) = match stream {
        Stream::Out => (&STDOUT_PIPE, &STDOUT_NULL),
        Stream::Err => (&STDERR_PIPE, &STDERR_NULL),
    };
    match pipe.get() {
        Some(end) => Sink::Pipe(end),
        None if null.load(Ordering::Relaxed) => Sink::Null,
        None => Sink::Log,
    }
}

/// Pourquoi une sortie standard a échoué.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamError {
    /// Le journal a refusé (voir [`write_log`]).
    Log(LogError),
    /// Le tuyau est rompu : son lecteur a fermé ou est mort.
    Broken,
}

/// Écrit `text` sur la sortie `stream` : le tuyau que le lanceur a relié
/// à ce flux, rien s'il l'a fermé, le journal sinon ([`write_log`]).
/// Capacités : celles de [`PipeEnd::write`] ou de [`write_log`].
///
/// # Errors
///
/// [`StreamError`].
pub fn write_stream(stream: Stream, text: &[u8]) -> Result<usize, StreamError> {
    match sink(stream) {
        Sink::Pipe(end) => end.write(text).map_err(|_| StreamError::Broken),
        Sink::Null => Ok(text.len()),
        Sink::Log => write_log(stream, text).map_err(StreamError::Log),
    }
}

/// Vide la sortie `stream` (un tuyau n'a rien en attente de ce côté).
///
/// # Errors
///
/// Le refus du journal.
pub fn flush_stream(stream: Stream) -> Result<(), StreamError> {
    match sink(stream) {
        Sink::Log => flush_log(stream).map_err(StreamError::Log),
        Sink::Pipe(_) | Sink::Null => Ok(()),
    }
}

/// Lit l'entrée standard : le tuyau `stdin` que le lanceur a relié, 0
/// (fin) sans lui. Capacités : celles de [`PipeEnd::read`].
pub fn read_stdin(buf: &mut [u8]) -> usize {
    if STDIO_TAKEN.load(Ordering::Relaxed) {
        return 0;
    }
    STDIN_PIPE.get().map_or(0, |end| end.read(buf))
}

/// Prend pour soi les tuyaux `stdin` et `stdout` que le lanceur a reliés :
/// ils portent dès lors un protocole (le pont d'une macro procédurale et
/// `rustc`), que plus rien d'autre ne lit ni n'écrit. La sortie standard
/// (`print!`, `io::stdout()`) va désormais à la sortie d'erreur, l'entrée
/// standard est vide. `None` si l'un des deux flux n'est pas un tuyau, ou
/// au second appel. Aucun appel au noyau.
#[must_use]
pub fn take_stdio() -> Option<(&'static PipeEnd, &'static PipeEnd)> {
    let (input, output) = (STDIN_PIPE.get()?, STDOUT_PIPE.get()?);
    // Une seule fois : celui qui pose le drapeau a les tuyaux.
    (!STDIO_TAKEN.swap(true, Ordering::Relaxed)).then_some((input, output))
}

/// Ferme les bouts de tuyau des flux standard : le parent voit la fin.
fn close_streams() {
    for pipe in [&STDOUT_PIPE, &STDERR_PIPE, &STDIN_PIPE] {
        if let Some(end) = pipe.get() {
            end.close();
        }
    }
}

/// Termine le processus avec `code` (les 32 bits de l'entier, tels quels),
/// après avoir vidé les restes de `stdout` et `stderr` au journal et
/// fermé les tuyaux des flux standard. Capacité : aucune (`process_exit`
/// vise le processus appelant), `notify` des tuyaux.
pub fn exit(code: i32) -> ! {
    flush_all();
    close_streams();
    basalte_sys::process_exit(u64::from(code.cast_unsigned()))
}

/// Fin anormale (`abort`, panique en `panic = abort`) : code
/// `EXIT_PANIC`, que le noyau et `init` reconnaissent. Capacités : celles
/// de [`exit`].
pub fn abort() -> ! {
    flush_all();
    close_streams();
    basalte_sys::process_exit(EXIT_PANIC)
}

/// Nom du fil courant, donné par `std` à [`start`].
static THREAD_NAME: SetOnce<fn(&mut [u8]) -> usize> = SetOnce::new();

/// Pile de secours du relais de faute du fil initial.
#[repr(C, align(16))]
struct AltStack(UnsafeCell<[u8; MAIN_ALT_BYTES]>);

const MAIN_ALT_BYTES: usize = 16 * 1024;

// SAFETY: seul le noyau y pose `rsp`, pour le relais du fil initial.
unsafe impl Sync for AltStack {}

static MAIN_ALT: AltStack = AltStack(UnsafeCell::new([0; MAIN_ALT_BYTES]));

/// Vecteur d'une faute de page.
const PAGE_FAULT: u64 = 14;

/// Pose le relais de faute du fil initial, sur [`MAIN_ALT`]. Capacité :
/// aucune (`thread_set_fault_handler` vise le fil appelant). Un refus
/// laisse le fil sans relais : une faute le tue sans message, comme avant.
///
/// # Safety
///
/// Fil initial, une fois.
unsafe fn set_main_fault_relay() {
    let top = MAIN_ALT.0.get().addr().saturating_add(MAIN_ALT_BYTES);
    if let Ok(top) = u64::try_from(top) {
        set_fault_relay(top);
    }
}

fn set_fault_relay(stack_top: u64) {
    let entry = (fault_relay as extern "C" fn(u64, u64, u64, u64) -> !) as usize as u64;
    let _ = basalte_sys::thread_set_fault_handler(entry, stack_top);
}

/// Vrai si `address` est dans une page de garde de pile : celle du fil
/// initial (juste au-dessus de son tampon de messages, disposition de
/// Basalte) ou celle d'une place de fil.
fn in_guard(address: u64) -> bool {
    let messages = MESSAGES.load(Ordering::Relaxed);
    let page = crate::threads::PAGE;
    let main = messages != 0
        && messages
            .checked_add(page)
            .is_some_and(|guard| (guard..guard.saturating_add(page)).contains(&address));
    main || crate::threads::guard_slot(address).is_some()
}

/// Écrit une ligne au journal sans prendre de verrou (le fil fautif peut
/// tenir celui des lignes en attente) ; sans journal, au tuyau de
/// `stderr`. Capacités : `log` (`log_write`), ou celles de
/// [`PipeEnd::write`].
fn relay_line(parts: &[&[u8]]) {
    let log = LOG.load(Ordering::Relaxed);
    let mut line = [0u8; 160];
    let mut len = 0;
    for &b in parts.iter().flat_map(|p| p.iter()) {
        if let Some(slot) = line.get_mut(len) {
            *slot = b;
            len = len.saturating_add(1);
        }
    }
    let line = line.get(..len).unwrap_or_default();
    if log != 0 {
        let _ = send_line(log, line);
    } else if let Some(end) = STDERR_PIPE.get() {
        // Sans journal (enfant d'un service) : le tuyau de `stderr`, que
        // le parent relaie.
        let mut rest = line;
        while let Some(n) = end.write(rest).ok().filter(|&n| n > 0) {
            rest = rest.get(n..).unwrap_or_default();
            if rest.is_empty() {
                let _ = end.write(b"\n");
                break;
            }
        }
    }
}

/// Écrit `value` en hexadécimal dans `out`, rend la tranche écrite.
fn hex(value: u64, out: &mut [u8; 18]) -> &[u8] {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut rest = value;
    for slot in out.iter_mut().rev() {
        let digit = usize::try_from(rest & 0xF).unwrap_or(0);
        *slot = DIGITS.get(digit).copied().unwrap_or(b'0');
        rest >>= 4;
    }
    let [zero, x, ..] = out;
    (*zero, *x) = (b'0', b'x');
    out
}

/// Relais de faute (appel 32 de Basalte) : le noyau l'appelle une fois,
/// sur la pile de secours du fil, avec l'adresse, l'instruction, le
/// vecteur et le code d'erreur de la faute ; il est alors retiré.
///
/// - Une faute de page dans une garde de pile est un débordement : `std`
///   écrit « thread '<nom>' has overflowed its stack » et « fatal runtime
///   error: stack overflow, aborting » au journal, puis le processus
///   termine comme un `abort` (code `EXIT_PANIC`), comme sous Unix.
/// - Toute autre faute est écrite au journal, puis refaite : sans relais,
///   le noyau tue le processus pour faute, et son parent la voit.
extern "C" fn fault_relay(address: u64, rip: u64, vector: u64, _error: u64) -> ! {
    if vector == PAGE_FAULT && in_guard(address) {
        let mut name = [0u8; 64];
        let len = THREAD_NAME
            .get()
            .map_or(0, |f| f(&mut name))
            .min(name.len());
        let name = match name.get(..len) {
            Some(n) if !n.is_empty() => n,
            _ => b"<unknown>".as_slice(),
        };
        relay_line(&[b"thread '", name, b"' has overflowed its stack"]);
        relay_line(&[b"fatal runtime error: stack overflow, aborting"]);
        abort();
    }
    let (mut a, mut r) = ([0u8; 18], [0u8; 18]);
    let mut v = [0u8; 18];
    relay_line(&[
        b"fatal fault: vector ",
        hex(vector, &mut v),
        b" at ",
        hex(address, &mut a),
        b", instruction ",
        hex(rip, &mut r),
    ]);
    flush_all();
    if vector == PAGE_FAULT
        && let Ok(address) = usize::try_from(address)
    {
        // SAFETY: aucune garantie voulue : la lecture est faite pour
        // fauter de nouveau, maintenant que le relais est retiré.
        unsafe { core::ptr::with_exposed_provenance::<u8>(address).read_volatile() };
    }
    // SAFETY: `ud2` faute toujours ; le relais est retiré, le noyau tue
    // le processus pour faute.
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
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

/// Genre d'horloge de `clock_now` : nanosecondes depuis le 1ᵉʳ janvier
/// 1970 (UTC), si le chargeur a transmis l'heure au noyau.
const CLOCK_UTC: u64 = 1;

/// Plus grande lecture de l'horloge monotone rendue jusqu'ici, pour que
/// `Instant` ne recule jamais.
static MONOTONIC: AtomicU64 = AtomicU64::new(0);

/// Nanosecondes de l'horloge monotone (depuis l'entrée du noyau), jamais
/// en recul. Capacité : aucune, et d'ordinaire aucun appel au noyau :
/// `clock_monotonic` lit le compteur de cycles et la page de l'horloge
/// que Basalte 0.15.0 projette en lecture seule dans chaque processus
/// (demande A24), la même valeur que `clock_now(Monotonic)` au même
/// instant ; repli sur cet appel quand la page ne convient pas (pas de
/// TSC, séquence en cours d'écriture). La plus grande valeur rendue est
/// gardée : deux fils sur deux cœurs ne voient jamais l'horloge reculer.
pub fn monotonic_ns() -> u64 {
    let now = basalte_sys::clock_monotonic();
    // Une lecture d'abord : l'écriture partagée (et la ligne de cache
    // disputée entre cœurs) seulement quand l'horloge a avancé.
    let last = MONOTONIC.load(Ordering::Relaxed);
    if now <= last {
        return last;
    }
    MONOTONIC.fetch_max(now, Ordering::Relaxed).max(now)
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
    /// Adresse de l'octet `offset` du tampon de messages (depuis son
    /// début), s'il est dans la page.
    fn field(&self, offset: u64) -> Option<*mut u8> {
        if offset >= PAGE {
            return None;
        }
        let address = usize::try_from(self.messages.checked_add(offset)?).ok()?;
        Some(core::ptr::with_exposed_provenance_mut(address))
    }

    /// Adresse de l'octet `offset` des données du tampon, s'il est dans la
    /// page.
    fn data(&self, offset: usize) -> Option<*mut u8> {
        self.field(BUFFER_DATA.checked_add(u64::try_from(offset).ok()?)?)
    }

    /// L'appel : `data` posées, réponse lue ; rend aussi le mot
    /// d'information de la réponse.
    fn exchange(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize, u64), Error> {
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
        Ok((answer.words, got, answer.info))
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
        self.exchange(words, data, reply)
            .map(|(words, got, _)| (words, got))
    }

    /// Comme [`KernelLink::call`], la réponse pouvant porter une poignée
    /// (une dérivation) : le tampon en accepte une (mot
    /// [`BUFFER_ACCEPT`], remis à 0 par le noyau à chaque message livré),
    /// installée à [`BUFFER_HANDLES`] et comptée dans les bits 9 à 11 du
    /// mot d'information de la réponse. Capacité : celle de `call`.
    fn call_taking(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize, Option<u64>), Error> {
        for (offset, byte) in (BUFFER_ACCEPT..).zip(1u64.to_le_bytes()) {
            let address = self.field(offset).ok_or(Error::InvalidArgument)?;
            // SAFETY: comme dans `exchange` : la page du tampon du fil.
            unsafe { address.write_volatile(byte) };
        }
        let (words, got, info) = self.exchange(words, data, reply)?;
        if info >> 9 & 7 != 1 {
            return Ok((words, got, None));
        }
        let mut raw = [0u8; 4];
        for (offset, byte) in (BUFFER_HANDLES..).zip(raw.iter_mut()) {
            let address = self.field(offset).ok_or(Error::InvalidArgument)?;
            // SAFETY: comme dans `exchange` ; le noyau y a installé la
            // poignée avant le retour de `call`.
            *byte = unsafe { address.read_volatile() };
        }
        Ok((words, got, Some(u64::from(u32::from_le_bytes(raw)))))
    }

    /// Ferme une poignée reçue que le client ne garde pas. Capacité :
    /// `handle_close` sur une poignée de ce processus.
    fn discard(&mut self, handle: u64) {
        let _ = basalte_sys::handle_close(handle);
    }
}

/// Renonce à la poignée dérivée `handle` de ce processus (voir
/// [`Files::release`] : ses copies montées chez un enfant cessent aussi de
/// servir), puis la ferme. Capacité : `handle` (`SEND`), appel `call`,
/// puis `handle_close`.
pub fn release_derived(handle: u64) {
    if let Ok(mut files) = files_at(handle) {
        let _ = files.release();
    }
    let _ = basalte_sys::handle_close(handle);
}

/// Les fichiers du processus, sur le service que le manifeste lui donne.
///
/// # Errors
///
/// [`FsError::NoService`] si le manifeste ne lui donne aucune capacité
/// `endpoint:` (ou pas de tampon de messages).
pub fn files() -> Result<Files<KernelLink>, FsError> {
    files_at(FS_ENDPOINT.load(Ordering::Relaxed))
}

/// L'espace de noms du processus (vide avant [`start`]).
#[must_use]
pub fn namespace() -> &'static Namespace {
    NAMESPACE.get().unwrap_or(&Namespace::EMPTY)
}

/// Les fichiers du service qui sert `path` dans l'espace de noms, et le
/// chemin dans son sous-arbre. Capacité : la poignée de ce service
/// (`SEND`), employée par les appels de [`Files`].
///
/// # Errors
///
/// Celles de [`Namespace::route`] ; [`FsError::NoService`] sans tampon de
/// messages.
pub fn route(path: &[u8]) -> Result<(Files<KernelLink>, u64, ServicePath), FsError> {
    let (endpoint, rest) = namespace().route(path)?;
    Ok((files_at(endpoint)?, endpoint, rest))
}

/// Une poignée du noyau neuve, bornée au dossier `path` de l'espace de
/// noms (en écriture si `write`), dérivée de celle du service qui le
/// sert ; à monter chez un enfant puis à rendre ([`release_derived`]).
/// Capacité : la poignée de ce service (`SEND`), appel `call` acceptant
/// une poignée en réponse.
///
/// # Errors
///
/// Celles de [`route`] et de [`Files::derive`].
pub fn derive(path: &[u8], write: bool) -> Result<u64, FsError> {
    let (mut files, _, rest) = route(path)?;
    files.derive(rest.as_bytes(), write)
}

/// Les fichiers du service au point d'appel `endpoint` (une poignée de
/// l'espace de noms, retenue par un fichier ouvert). Capacité : cette
/// poignée (`SEND`).
///
/// # Errors
///
/// [`FsError::NoService`] pour la poignée 0 ou sans tampon de messages.
pub fn files_at(endpoint: u64) -> Result<Files<KernelLink>, FsError> {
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
    alt_top: u64,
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

/// Suite du départ : retient le tampon de messages du fil, pose son
/// relais de faute sur la pile de secours de la place, appelle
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
        alt_top,
    } = unsafe { start.read() };
    THREAD_MESSAGES.set(messages);
    set_fault_relay(alt_top);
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
            alt_top: layout.alt_top,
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
