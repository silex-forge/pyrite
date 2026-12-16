//! Anneau d'octets d'un tuyau — logique pure, essayée sur l'hôte et sous
//! Miri (accès concurrents et en-tête hostile compris).
//!
//! Un tuyau de Silex n'est pas un objet du noyau (conception de Basalte,
//! 0.12.0) : c'est une `Memory` partagée entre deux processus, qui porte
//! cet anneau, et deux notifications, « données » (signalée par
//! l'écrivain) et « place » (signalée par le lecteur). Cette crate n'attend
//! jamais ici : [`Ring::write`] et [`Ring::read`] rendent
//! [`Step::WouldBlock`], et l'appelant attend la notification de l'autre
//! côté.
//!
//! En-tête (64 octets au début de la mémoire) : octets écrits depuis le
//! début (mot de l'écrivain), octets lus (mot du lecteur), drapeau
//! « écrivain fermé », drapeau « lecteur fermé ». Le reste est l'anneau.
//! Le pair est un autre processus : ses mots ne sont jamais crus sur
//! parole (positions bornées par la capacité, jamais de lecture ni
//! d'écriture hors de l'anneau ; un en-tête incohérent ferme le tuyau).

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Octets de l'en-tête.
pub const HEADER_BYTES: usize = 64;

/// En-tête partagé de l'anneau.
#[repr(C)]
#[derive(Debug)]
pub struct Header {
    /// Octets écrits depuis le début (seul l'écrivain l'écrit).
    pub written: AtomicU64,
    /// Octets lus depuis le début (seul le lecteur l'écrit).
    pub read: AtomicU64,
    /// Non nul : l'écrivain a fermé (fin de fichier après les données).
    pub writer_closed: AtomicU32,
    /// Non nul : le lecteur a fermé (l'écriture rend `BrokenPipe`).
    pub reader_closed: AtomicU32,
}

const _: () = assert!(size_of::<Header>() <= HEADER_BYTES);

/// Ce qu'une lecture ou une écriture a pu faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Tant d'octets lus ou écrits (au moins un).
    Done(usize),
    /// Rien à lire, ou plus de place : attendre l'autre côté.
    WouldBlock,
    /// Lecture : fin de fichier (écrivain fermé, tout lu). Écriture :
    /// lecteur fermé. Aussi : en-tête incohérent.
    Closed,
}

/// Un anneau sur une mémoire partagée.
#[derive(Debug)]
pub struct Ring {
    header: *const Header,
    data: *mut u8,
    capacity: u64,
}

// SAFETY: l'anneau ne touche la mémoire que par l'en-tête atomique et des
// copies d'octets dans la partie que les positions lui réservent (le
// lecteur seul lit `[read, written)`, l'écrivain seul écrit hors d'elle).
unsafe impl Send for Ring {}
// SAFETY: idem ; un même côté employé par deux fils est sérialisé par son
// appelant (`std` le met sous un verrou).
unsafe impl Sync for Ring {}

impl Ring {
    /// L'anneau sur `bytes` octets à `base` ; `None` s'ils ne tiennent pas
    /// un en-tête et au moins un octet.
    ///
    /// # Safety
    ///
    /// `[base, base + bytes)` est projeté en lecture et écriture, aligné
    /// sur 8, pour toute la vie de l'anneau, et n'est touché que par des
    /// anneaux (l'autre côté pouvant être un autre processus).
    #[must_use]
    pub unsafe fn new(base: *mut u8, bytes: usize) -> Option<Self> {
        let capacity = bytes.checked_sub(HEADER_BYTES).filter(|&c| c > 0)?;
        Some(Self {
            header: base.cast::<Header>(),
            // SAFETY: dans la projection, par le contrat.
            data: unsafe { base.add(HEADER_BYTES) },
            capacity: u64::try_from(capacity).ok()?,
        })
    }

    fn header(&self) -> &Header {
        // SAFETY: l'en-tête est dans la projection (contrat de `new`),
        // aligné, et n'est lu et écrit qu'atomiquement.
        unsafe { &*self.header }
    }

    /// Octets que l'anneau tient.
    #[must_use]
    pub fn capacity(&self) -> u64 {
        self.capacity
    }

    /// Octets en attente entre les positions `read` et `written`
    /// (comptées modulo 2⁶⁴), ou `None` si l'en-tête est incohérent (plus
    /// d'octets en attente que la capacité, lecteur en avance).
    fn pending(&self, read: u64, written: u64) -> Option<u64> {
        Some(written.wrapping_sub(read)).filter(|&n| n <= self.capacity)
    }

    /// Copie entre `buf` et l'anneau à partir de la position `at`, en deux
    /// morceaux au plus ; `to_ring` : sens de la copie.
    fn copy(&self, at: u64, buf: *mut u8, len: usize, to_ring: bool) {
        // `capacity > 0` (voir `new`) : ni division par zéro ni débordement.
        let start = at.checked_rem(self.capacity).unwrap_or(0);
        let room = self.capacity.saturating_sub(start);
        let first = usize::try_from(room).map_or(len, |room| room.min(len));
        let pieces = [
            (start, 0usize, first),
            (0, first, len.saturating_sub(first)),
        ];
        for (ring_at, buf_at, n) in pieces {
            if n == 0 {
                continue;
            }
            let Ok(ring_at) = usize::try_from(ring_at) else {
                return;
            };
            // SAFETY: `ring_at + n ≤ capacity` (premier morceau jusqu'à la
            // fin de l'anneau, second depuis le début, `len ≤ capacity`) ;
            // `buf_at + n ≤ len`, la taille de `buf` ; les octets sont à ce
            // côté seul (voir `Ring`).
            unsafe {
                let ring = self.data.add(ring_at);
                let user = buf.add(buf_at);
                if to_ring {
                    core::ptr::copy_nonoverlapping(user.cast_const(), ring, n);
                } else {
                    core::ptr::copy_nonoverlapping(ring.cast_const(), user, n);
                }
            }
        }
    }

    /// Écrit ce qui tient de `buf` (côté écrivain).
    pub fn write(&self, buf: &[u8]) -> Step {
        let h = self.header();
        if h.reader_closed.load(Ordering::Acquire) != 0 {
            return Step::Closed;
        }
        let written = h.written.load(Ordering::Relaxed);
        let read = h.read.load(Ordering::Acquire);
        let Some(pending) = self.pending(read, written) else {
            return Step::Closed;
        };
        let room = self.capacity.saturating_sub(pending);
        let n = usize::try_from(room).map_or(buf.len(), |r| r.min(buf.len()));
        if n == 0 {
            return if buf.is_empty() {
                Step::Done(0)
            } else {
                Step::WouldBlock
            };
        }
        self.copy(written, buf.as_ptr().cast_mut(), n, true);
        h.written
            .store(written.wrapping_add(n as u64), Ordering::Release);
        Step::Done(n)
    }

    /// Lit ce qui est là, au plus `buf.len()` octets (côté lecteur).
    pub fn read(&self, buf: &mut [u8]) -> Step {
        let h = self.header();
        let read = h.read.load(Ordering::Relaxed);
        // Le drapeau avant la position : tout ce qui a été écrit avant la
        // fermeture est vu.
        let closed = h.writer_closed.load(Ordering::Acquire) != 0;
        let written = h.written.load(Ordering::Acquire);
        let Some(pending) = self.pending(read, written) else {
            return Step::Closed;
        };
        let n = usize::try_from(pending).map_or(buf.len(), |p| p.min(buf.len()));
        if n == 0 {
            return if buf.is_empty() {
                Step::Done(0)
            } else if closed {
                Step::Closed
            } else {
                Step::WouldBlock
            };
        }
        self.copy(read, buf.as_mut_ptr(), n, false);
        h.read.store(read.wrapping_add(n as u64), Ordering::Release);
        Step::Done(n)
    }

    /// L'écrivain ferme : le lecteur verra la fin après les données.
    pub fn close_writer(&self) {
        self.header().writer_closed.store(1, Ordering::Release);
    }

    /// Le lecteur ferme : l'écrivain verra `Closed`.
    pub fn close_reader(&self) {
        self.header().reader_closed.store(1, Ordering::Release);
    }
}

#[cfg(test)]
mod tests;
