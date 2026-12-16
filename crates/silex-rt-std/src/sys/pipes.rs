//! Tuyaux : un anneau ([`crate::ring`]) dans une `Memory` partagée et deux
//! notifications, « données » (l'écrivain la signale, le lecteur l'attend)
//! et « place » (l'inverse) — conception de Basalte 0.12.0, aucun objet du
//! noyau de plus.
//!
//! Un bout de tuyau est projeté dans une case de 1 Mio d'adresses à partir
//! de 4 Tio (64 cases). Le bout d'un parent connaît le processus de
//! l'autre côté (une poignée dupliquée) : s'il meurt sans fermer (faute,
//! `kill`), l'attente, bornée à 50 ms, le voit et rend la fin de fichier
//! ou `BrokenPipe`. Un enfant ne connaît pas son parent : il n'en a pas
//! besoin, le démontage d'un processus mort tue ses enfants (Basalte).

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use basalte_sys::{ACCESS_READ, ACCESS_WRITE, Error, INIT_SELF, PROCESS_DEAD};

use crate::ring::{Ring, Step};

/// Pages de l'anneau d'un tuyau (64 Kio, en-tête compris).
pub const RING_PAGES: u64 = 16;
const PAGE: u64 = 4096;
const PIPE_BASE: u64 = 4 << 40;
const CASE_BYTES: u64 = 1 << 20;
/// Cases occupées (un bit par case).
static CASES: AtomicU64 = AtomicU64::new(0);
/// Bit signalé sur une notification de tuyau.
const BIT: u64 = 1;
/// Attente bornée quand l'autre côté est un processus connu.
const PEER_CHECK_NS: u64 = 50_000_000;

fn claim_case() -> Option<u32> {
    let mut used = CASES.load(Ordering::Relaxed);
    loop {
        let free = (!used).trailing_zeros();
        if free >= 64 {
            return None;
        }
        match CASES.compare_exchange_weak(
            used,
            used | 1 << free,
            Ordering::Acquire,
            Ordering::Relaxed,
        ) {
            Ok(_) => return Some(free),
            Err(now) => used = now,
        }
    }
}

fn release_case(case: u32) {
    CASES.fetch_and(!(1u64 << case), Ordering::Release);
}

fn case_va(case: u32) -> u64 {
    // `case < 64` : au plus 4 Tio + 64 Mio.
    PIPE_BASE.saturating_add(u64::from(case).saturating_mul(CASE_BYTES))
}

/// Erreur d'un bout de tuyau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PipeError {
    /// L'autre côté a fermé ou est mort (écriture).
    Broken,
    /// Plus de case d'adresses pour un tuyau (64 au plus).
    TooMany,
    /// Le noyau a refusé.
    Kernel(Error),
}

/// Un bout de tuyau, lecteur ou écrivain.
#[derive(Debug)]
pub struct PipeEnd {
    ring: Ring,
    case: u32,
    memory: u64,
    data: u64,
    room: u64,
    writer: bool,
    /// Processus de l'autre côté (poignée à nous), 0 s'il n'est pas connu.
    peer: AtomicU64,
    closed: AtomicBool,
}

impl PipeEnd {
    /// Tuyau neuf, dont ce processus tient un bout (`writer` : l'écrivain)
    /// et dont il donnera l'autre par [`PipeEnd::handles`]. Capacités :
    /// `memory_create` (au compte du processus), `memory_map` par la
    /// poignée du processus lui-même, deux `notification_create`.
    ///
    /// # Errors
    ///
    /// Plus de case ([`PipeError::TooMany`]) ou refus du noyau ; rien
    /// n'est gardé alors.
    pub fn create(writer: bool) -> Result<Self, PipeError> {
        let memory = basalte_sys::memory_create(RING_PAGES).map_err(PipeError::Kernel)?;
        let notifications = basalte_sys::notification_create().and_then(|data| {
            basalte_sys::notification_create()
                .inspect_err(|_| {
                    let _ = basalte_sys::handle_close(data);
                })
                .map(|room| (data, room))
        });
        let (data, room) = match notifications {
            Ok(pair) => pair,
            Err(e) => {
                let _ = basalte_sys::handle_close(memory);
                return Err(PipeError::Kernel(e));
            }
        };
        Self::adopt(memory, data, room, writer).inspect_err(|_| {
            for h in [memory, data, room] {
                let _ = basalte_sys::handle_close(h);
            }
        })
    }

    /// Le bout que décrivent trois poignées reçues (`memory`, `data`,
    /// `room`) : projeté ici. Capacité : la `Memory` (`READ`, `WRITE`,
    /// `MAP`), projetée par la poignée du processus lui-même.
    ///
    /// # Errors
    ///
    /// Plus de case, ou le noyau refuse la projection ; les poignées
    /// restent à l'appelant.
    pub fn adopt(memory: u64, data: u64, room: u64, writer: bool) -> Result<Self, PipeError> {
        let case = claim_case().ok_or(PipeError::TooMany)?;
        let va = case_va(case);
        let mapped = basalte_sys::memory_map(
            u64::from(INIT_SELF),
            memory,
            va,
            0,
            RING_PAGES,
            ACCESS_READ | ACCESS_WRITE,
        );
        if let Err(e) = mapped {
            release_case(case);
            return Err(PipeError::Kernel(e));
        }
        let bytes = usize::try_from(RING_PAGES * PAGE).unwrap_or(0);
        let address = usize::try_from(va).unwrap_or(0);
        // SAFETY: `RING_PAGES` pages projetées à l'instant en lecture et
        // écriture à `va` (alignée sur une page), dans une case à ce bout
        // seul, retirées seulement par `drop` ; l'autre côté n'y touche
        // que par un anneau.
        let ring = unsafe { Ring::new(core::ptr::with_exposed_provenance_mut(address), bytes) };
        let Some(ring) = ring else {
            if basalte_sys::spawn::unmap_all(va, RING_PAGES) {
                release_case(case);
            }
            return Err(PipeError::Kernel(Error::InvalidArgument));
        };
        Ok(Self {
            ring,
            case,
            memory,
            data,
            room,
            writer,
            peer: AtomicU64::new(0),
            closed: AtomicBool::new(false),
        })
    }

    /// Les poignées à donner à l'autre côté : mémoire, « données », « place ».
    #[must_use]
    pub fn handles(&self) -> (u64, u64, u64) {
        (self.memory, self.data, self.room)
    }

    /// L'autre côté est le processus `process` : ce bout en garde une
    /// poignée dupliquée (droits de lecture d'état) pour voir sa mort.
    /// Capacité : `handle_duplicate` de la poignée de l'enfant.
    pub fn watch(&self, process: u64) {
        let rights = u64::from(basalte_sys::Rights::READ.bits());
        if let Ok(dup) = basalte_sys::handle_duplicate(process, rights, 0, 0) {
            let old = self.peer.swap(dup, Ordering::AcqRel);
            if old != 0 {
                let _ = basalte_sys::handle_close(old);
            }
        }
    }

    /// Faux si l'autre côté connu est mort (ou illisible).
    fn peer_alive(&self) -> bool {
        let peer = self.peer.load(Ordering::Acquire);
        peer == 0 || basalte_sys::process_status(peer).is_ok_and(|s| s.state & 0xFF != PROCESS_DEAD)
    }

    /// Attend la notification `notification` : sans fin si l'autre côté
    /// n'est pas connu, 50 ms sinon. Faux si l'attente ne peut plus
    /// aboutir (autre côté mort, refus du noyau).
    fn wait_for(&self, notification: u64) -> bool {
        let known = self.peer.load(Ordering::Acquire) != 0;
        let deadline = if known {
            super::monotonic_ns().saturating_add(PEER_CHECK_NS)
        } else {
            u64::MAX
        };
        match basalte_sys::wait(notification, deadline) {
            Ok(_) => true,
            Err(Error::TimedOut) => self.peer_alive(),
            Err(_) => false,
        }
    }

    /// Lit au plus `buf.len()` octets, en attendant qu'il y en ait ; 0 :
    /// fin de fichier (écrivain fermé, ou mort sans fermer). Capacités :
    /// `wait` sur « données », `notify` de « place ».
    pub fn read(&self, buf: &mut [u8]) -> usize {
        loop {
            match self.ring.read(buf) {
                Step::Done(n) => {
                    let _ = basalte_sys::notify(self.room, BIT);
                    return n;
                }
                Step::Closed => return 0,
                Step::WouldBlock => {
                    if !self.wait_for(self.data) {
                        // Ce qui a été écrit avant la mort se lit encore.
                        return match self.ring.read(buf) {
                            Step::Done(n) => n,
                            _ => 0,
                        };
                    }
                }
            }
        }
    }

    /// Écrit une partie de `buf` (au moins un octet), en attendant de la
    /// place. Capacités : `wait` sur « place », `notify` de « données ».
    ///
    /// # Errors
    ///
    /// [`PipeError::Broken`] si le lecteur a fermé ou est mort.
    pub fn write(&self, buf: &[u8]) -> Result<usize, PipeError> {
        loop {
            match self.ring.write(buf) {
                Step::Done(n) => {
                    let _ = basalte_sys::notify(self.data, BIT);
                    return Ok(n);
                }
                Step::Closed => return Err(PipeError::Broken),
                Step::WouldBlock => {
                    if !self.wait_for(self.room) {
                        return Err(PipeError::Broken);
                    }
                }
            }
        }
    }

    /// Ferme ce bout (une fois) : l'autre côté voit la fin de fichier
    /// (écrivain) ou `BrokenPipe` (lecteur). Capacité : `notify`.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        if self.writer {
            self.ring.close_writer();
            let _ = basalte_sys::notify(self.data, BIT);
        } else {
            self.ring.close_reader();
            let _ = basalte_sys::notify(self.room, BIT);
        }
    }
}

impl Drop for PipeEnd {
    /// Ferme, retire la projection, ferme les poignées. Capacités :
    /// `memory_unmap` par la poignée du processus lui-même,
    /// `handle_close`.
    fn drop(&mut self) {
        self.close();
        let va = case_va(self.case);
        let unmapped = basalte_sys::spawn::unmap_all(va, RING_PAGES);
        for h in [self.memory, self.data, self.room, *self.peer.get_mut()] {
            if h != 0 {
                let _ = basalte_sys::handle_close(h);
            }
        }
        // Une projection qui resterait garde sa case.
        if unmapped {
            release_case(self.case);
        }
    }
}
