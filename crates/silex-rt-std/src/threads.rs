//! Les fils que `std` crée — logique pure, essayée sur l'hôte et sous
//! Miri : où va chaque fil dans l'espace d'adresses, et à qui est sa place.
//!
//! Chaque fil a une place de [`SLOT_BYTES`] octets d'adresses à partir de
//! [`SLOT_BASE`], loin du tas (512 Gio). Dans sa place, de bas en haut :
//!
//! ```text
//! | garde | pile ………… | bloc des variables locales | messages | secours | (vide)
//!   1 page  (vers le bas)  Template::block_size        1 page    4 pages
//! ```
//!
//! La page de garde n'est jamais projetée : une pile qui déborde y fait une
//! faute (le noyau termine le processus, cause `Fault`) au lieu d'écraser
//! la place voisine ; le relais de faute du fil (`thread_set_fault_handler`)
//! la reconnaît, sur sa pile de secours, et écrit le débordement. Le reste
//! de la place, au-dessus, n'est pas projeté non plus. La pile, le bloc et le tampon de messages du fil sont une seule
//! `Memory`, projetée d'un tenant juste au-dessus de la garde.
//!
//! Une place libre garde la projection de son dernier fil, réemployée
//! par le suivant (voir [`Slots::claim_for`]).
//!
//! Une place est libre, tenue (par celui qui crée le fil, puis par le
//! `JoinHandle` qui l'attendra, puis par qui la démonte), ou détachée (le
//! `JoinHandle` a été lâché : la place est rendue par une création
//! suivante, une fois le fil fini).

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU8, Ordering};

/// Taille d'une page.
pub const PAGE: u64 = 4096;
/// Début des places des fils : 1 Tio.
pub const SLOT_BASE: u64 = 1 << 40;
/// Octets d'adresses d'une place : 64 Mio.
pub const SLOT_BYTES: u64 = 64 << 20;
/// Nombre de places, donc de fils vivants (le fil initial en plus).
pub const SLOTS: usize = 64;

/// Pages de la pile de secours du relais de faute.
pub const ALT_PAGES: u64 = 4;

/// Octets réservés au sommet de la pile pour ce que le fil reçoit à son
/// départ (alignés sur 16, comme la pile l'exige).
pub const START_RECORD: u64 = 32;

/// Où va un fil dans sa place. Toutes les adresses sont alignées sur une
/// page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Début de la place : la page de garde.
    pub guard: u64,
    /// Début de la projection (la pile, du bas).
    pub mapped: u64,
    /// Pages projetées : pile, bloc, messages.
    pub pages: u64,
    /// Sommet de la pile (exclu).
    pub stack_top: u64,
    /// Début du bloc des variables locales.
    pub block: u64,
    /// Page du tampon de messages.
    pub messages: u64,
    /// Rang de cette page dans la `Memory`.
    pub message_page: u64,
    /// Sommet de la pile de secours (exclu), au-dessus des messages.
    pub alt_top: u64,
}

fn pages_for(bytes: u64) -> Option<u64> {
    Some(bytes.checked_add(PAGE - 1)? / PAGE)
}

impl Layout {
    /// La place `slot` pour une pile d'au moins `stack_bytes` octets (une
    /// page au moins) et un bloc de `block_bytes` octets ; `None` si elle
    /// n'y tient pas ou si `slot` n'existe pas.
    #[must_use]
    pub fn new(slot: usize, stack_bytes: u64, block_bytes: u64) -> Option<Self> {
        if slot >= SLOTS {
            return None;
        }
        let guard = SLOT_BASE.checked_add(SLOT_BYTES.checked_mul(u64::try_from(slot).ok()?)?)?;
        let stack_pages = pages_for(stack_bytes)?.max(1);
        let block_pages = pages_for(block_bytes)?.max(1);
        let message_page = stack_pages.checked_add(block_pages)?;
        let pages = message_page.checked_add(1)?.checked_add(ALT_PAGES)?;
        // La garde, puis la projection : tout doit tenir dans la place.
        if pages.checked_add(1)?.checked_mul(PAGE)? > SLOT_BYTES {
            return None;
        }
        // Tout tient dans la place (vérifié ci-dessus) : pas de débordement.
        let at = |pages: u64| guard.checked_add(pages.checked_add(1)?.checked_mul(PAGE)?);
        let stack_top = at(stack_pages)?;
        Some(Self {
            guard,
            mapped: at(0)?,
            pages,
            stack_top,
            block: stack_top,
            messages: at(message_page)?,
            message_page,
            alt_top: at(pages)?,
        })
    }

    /// La place `slot` dont la projection gardée a `pages` pages : la pile
    /// prend tout ce que le bloc et les messages laissent (au moins ce
    /// qu'on demandait, puisque la projection était assez grande) ; `None`
    /// si `pages` ne tient pas un bloc, des messages et une page de pile.
    #[must_use]
    pub fn reuse(slot: usize, pages: u64, block_bytes: u64) -> Option<Self> {
        let block_pages = pages_for(block_bytes)?.max(1);
        let stack_pages = pages
            .checked_sub(block_pages)?
            .checked_sub(1)?
            .checked_sub(ALT_PAGES)?;
        if stack_pages == 0 {
            return None;
        }
        Self::new(slot, stack_pages.checked_mul(PAGE)?, block_bytes)
    }

    /// Plus grande pile qu'une place accorde avec un bloc de
    /// `block_bytes` octets.
    #[must_use]
    pub fn max_stack(block_bytes: u64) -> u64 {
        let block_pages = pages_for(block_bytes).unwrap_or(u64::MAX).max(1);
        (SLOT_BYTES / PAGE)
            .saturating_sub(block_pages)
            .saturating_sub(2)
            .saturating_sub(ALT_PAGES)
            .saturating_mul(PAGE)
    }
}

/// La place dont `address` est dans la page de garde, s'il y en a une.
#[must_use]
pub fn guard_slot(address: u64) -> Option<usize> {
    let offset = address.checked_sub(SLOT_BASE)?;
    let slot = usize::try_from(offset / SLOT_BYTES).ok()?;
    (slot < SLOTS && offset % SLOT_BYTES < PAGE).then_some(slot)
}

/// Ce que le démontage d'un fil doit rendre au noyau.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Début de la projection.
    pub mapped: u64,
    /// Pages projetées.
    pub pages: u64,
    /// Poignée de la `Memory` (pile, bloc, messages).
    pub memory: u64,
    /// Poignée de la notification de fin du fil.
    pub done: u64,
    /// Poignée du fil.
    pub thread: u64,
}

impl Held {
    const EMPTY: Self = Self {
        mapped: 0,
        pages: 0,
        memory: 0,
        done: 0,
        thread: 0,
    };
}

const FREE: u8 = 0;
const HELD: u8 = 1;
const DETACHED: u8 = 2;

/// Les places et ce que chacune tient.
pub struct Slots {
    states: [AtomicU8; SLOTS],
    held: [UnsafeCell<Held>; SLOTS],
}

// SAFETY: `held[i]` n'est touché que par le détenteur de la place `i`
// ([`Owned`]), qui l'a prise par un `compare_exchange` en `Acquire` et la
// rend par un `store` en `Release` : jamais deux à la fois.
unsafe impl Sync for Slots {}

impl Default for Slots {
    fn default() -> Self {
        Self::new()
    }
}

impl Slots {
    /// Toutes les places libres.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            states: [const { AtomicU8::new(FREE) }; SLOTS],
            held: [const { UnsafeCell::new(Held::EMPTY) }; SLOTS],
        }
    }

    fn take(&self, index: usize, from: u8) -> Option<Owned<'_>> {
        let state = self.states.get(index)?;
        let held = self.held.get(index)?;
        state
            .compare_exchange(from, HELD, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Owned { state, held, index })
    }

    /// Prend une place libre pour un fil de `pages` pages : d'abord une
    /// dont la projection gardée les contient (réemployée telle quelle,
    /// sans appel au noyau), sinon une vide, sinon une autre (dont le
    /// demandeur rend la projection trop petite) ; `None` si toutes sont
    /// prises.
    ///
    /// Garder la projection d'un fil fini évite d'attendre le noyau, qui
    /// rend la mémoire d'un objet détruit par pas bornés à chaque
    /// battement : des créations rapprochées épuiseraient sinon le quota.
    pub fn claim_for(&self, pages: u64) -> Option<Owned<'_>> {
        let fits = |h: &Held| h.memory != 0 && h.pages >= pages;
        let empty = |h: &Held| h.memory == 0;
        let any = |_: &Held| true;
        let passes: [&dyn Fn(&Held) -> bool; 3] = [&fits, &empty, &any];
        passes.iter().find_map(|wanted| {
            (0..SLOTS).find_map(|i| {
                let mut owned = self.take(i, FREE)?;
                if wanted(owned.held()) {
                    // Seule la projection se garde d'un fil à l'autre.
                    let held = owned.held();
                    *held = if held.memory == 0 {
                        Held::EMPTY
                    } else {
                        Held {
                            done: 0,
                            thread: 0,
                            ..*held
                        }
                    };
                    Some(owned)
                } else {
                    owned.free();
                    None
                }
            })
        })
    }

    /// Prend la place détachée `index`, pour voir si son fil a fini ;
    /// `None` si elle n'est pas détachée (ou qu'un autre la prend).
    pub fn take_detached(&self, index: usize) -> Option<Owned<'_>> {
        self.take(index, DETACHED)
    }

    /// Places libres.
    pub fn free_count(&self) -> usize {
        self.states
            .iter()
            .filter(|s| s.load(Ordering::Relaxed) == FREE)
            .count()
    }
}

/// Une place tenue : son détenteur seul lit et écrit ce qu'elle tient.
/// Lâchée sans [`Owned::free`] ni [`Owned::detach`], elle reste tenue pour
/// toujours (ce qu'on fait d'une place dont la projection n'a pas pu être
/// rendue : jamais réemployée par-dessus).
pub struct Owned<'a> {
    state: &'a AtomicU8,
    held: &'a UnsafeCell<Held>,
    index: usize,
}

impl core::fmt::Debug for Owned<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Owned")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}

impl core::fmt::Debug for Slots {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Slots").finish_non_exhaustive()
    }
}

impl Owned<'_> {
    /// Rang de la place.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Ce que la place tient.
    pub fn held(&mut self) -> &mut Held {
        // SAFETY: `self` est le seul détenteur de la place (voir `Slots`) ;
        // l'emprunt est lié à `&mut self`.
        unsafe { &mut *self.held.get() }
    }

    fn set(self, state: u8) {
        self.state.store(state, Ordering::Release);
    }

    /// Rend la place, libre.
    pub fn free(self) {
        self.set(FREE);
    }

    /// Détache la place : son fil tourne encore, une création suivante la
    /// rendra quand il aura fini.
    pub fn detach(self) {
        self.set(DETACHED);
    }
}

#[cfg(test)]
mod tests;
