//! Ce que `sbuild` occupe lui-même, pour ne lancer que les unités que
//! son quota peut encore porter.
//!
//! Sous Silex, le quota d'un enfant est pris sur celui du parent : avec
//! `-j N`, `sbuild` doit garder de quoi vivre (son image, ses piles, son
//! tas) plus `N` quotas d'unité. Le tas est compté par [`Counting`],
//! l'allocateur global de l'exécutable `sbuild` ; l'image et les piles
//! par la réserve fixe (`--reserve`).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static IN_USE: AtomicU64 = AtomicU64::new(0);

/// L'allocateur du système, qui compte les octets du tas en usage.
pub struct Counting;

// SAFETY: chaque appel est transmis tel quel à `System` ; le compte ne
// touche à aucun bloc.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: même contrat que l'appelant.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            IN_USE.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: même contrat que l'appelant.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            IN_USE.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: même contrat que l'appelant.
        unsafe { System.dealloc(ptr, layout) };
        IN_USE.fetch_sub(layout.size() as u64, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: même contrat que l'appelant.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            IN_USE.fetch_sub(layout.size() as u64, Ordering::Relaxed);
            IN_USE.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        p
    }
}

/// Octets du tas en usage (0 si [`Counting`] n'est pas l'allocateur).
#[must_use]
pub fn heap_in_use() -> u64 {
    IN_USE.load(Ordering::Relaxed)
}

/// Ce que `sbuild` occupe : la réserve fixe plus le double du tas en
/// usage (l'allocateur prend sa mémoire par blocs, et le tas qui sert
/// grandit encore entre deux lancements).
#[must_use]
pub fn own(reserve: u64, heap: u64) -> u64 {
    reserve.saturating_add(heap.saturating_mul(2))
}

/// Unités de `per_job` octets que `budget` porte encore quand `sbuild` en
/// occupe `own` (toutes, sans quota).
#[must_use]
pub fn fit(budget: Option<u64>, own: u64, per_job: u64) -> usize {
    let Some(budget) = budget else {
        return usize::MAX;
    };
    budget
        .saturating_sub(own)
        .checked_div(per_job)
        .map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    #[test]
    fn own_counts_twice_the_heap() {
        assert_eq!(own(64 * MIB, 0), 64 * MIB);
        assert_eq!(own(64 * MIB, 10 * MIB), 84 * MIB);
        assert_eq!(own(u64::MAX, 1), u64::MAX);
    }

    #[test]
    fn fit_leaves_room_for_sbuild() {
        assert_eq!(fit(None, 0, 600 * MIB), usize::MAX);
        assert_eq!(fit(Some(2400 * MIB), 0, 1100 * MIB), 2);
        // Le cas du scénario : 2 × 1100 Mio tiennent dans 2400 Mio, plus
        // ce que sbuild occupe, non.
        assert_eq!(fit(Some(2400 * MIB), 250 * MIB, 1100 * MIB), 1);
        assert_eq!(fit(Some(1000 * MIB), 64 * MIB, 1100 * MIB), 0);
        assert_eq!(fit(Some(MIB), 0, 0), usize::MAX);
    }
}
