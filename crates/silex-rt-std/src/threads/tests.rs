#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

use super::*;

#[test]
fn a_slot_has_its_guard_then_stack_block_and_messages() {
    let l = Layout::new(3, 256 * 1024, 100).unwrap();
    assert_eq!(l.guard, SLOT_BASE + 3 * SLOT_BYTES);
    assert_eq!(l.mapped, l.guard + PAGE);
    assert_eq!(l.stack_top, l.mapped + 64 * PAGE);
    assert_eq!(l.block, l.stack_top);
    assert_eq!(l.messages, l.block + PAGE);
    assert_eq!(l.message_page, 65);
    assert_eq!(l.pages, 66 + ALT_PAGES);
    assert_eq!(l.alt_top, l.messages + (1 + ALT_PAGES) * PAGE);
    assert_eq!(l.stack_top % 16, 0);
    // Rien ne déborde sur la place suivante.
    assert!(l.mapped + l.pages * PAGE <= l.guard + SLOT_BYTES);
}

#[test]
fn sizes_are_rounded_up_and_never_zero() {
    let l = Layout::new(0, 0, 0).unwrap();
    assert_eq!((l.pages, l.message_page), (3 + ALT_PAGES, 2));
    let l = Layout::new(0, PAGE + 1, 2 * PAGE + 1).unwrap();
    assert_eq!(l.stack_top - l.mapped, 2 * PAGE);
    assert_eq!(l.messages - l.block, 3 * PAGE);
}

#[test]
fn a_stack_must_fit_in_its_slot() {
    let max = Layout::max_stack(100);
    let l = Layout::new(SLOTS - 1, max, 100).unwrap();
    assert_eq!(l.mapped + l.pages * PAGE, l.guard + SLOT_BYTES);
    assert_eq!(Layout::new(0, max + 1, 100), None);
    assert_eq!(Layout::new(0, u64::MAX, 0), None);
    assert_eq!(Layout::new(0, 0, u64::MAX), None);
    assert_eq!(Layout::new(SLOTS, 0, 0), None);
}

#[test]
fn slots_are_claimed_freed_and_detached() {
    let slots = Slots::new();
    let mut first = slots.claim_for(1).unwrap();
    first.held().thread = 7;
    let second = slots.claim_for(1).unwrap();
    assert_ne!(first.index(), second.index());
    assert_eq!(slots.free_count(), SLOTS - 2);
    // Une place tenue ne se reprend pas comme détachée.
    assert!(slots.take_detached(first.index()).is_none());
    let index = first.index();
    first.detach();
    let mut back = slots.take_detached(index).unwrap();
    assert_eq!(back.held().thread, 7);
    assert!(slots.take_detached(index).is_none());
    back.free();
    second.free();
    assert_eq!(slots.free_count(), SLOTS);
    // Une place libre sans projection est vide.
    let mut again = slots.claim_for(1).unwrap();
    assert_eq!(*again.held(), Held::default());
}

#[test]
fn every_slot_once_then_none() {
    let slots = Slots::new();
    let taken: Vec<_> = (0..SLOTS).map(|_| slots.claim_for(1).unwrap()).collect();
    assert!(slots.claim_for(1).is_none());
    // Une place lâchée sans être rendue reste tenue.
    drop(taken);
    assert!(slots.claim_for(1).is_none());
}

#[test]
fn concurrent_claims_never_share_a_slot() {
    static SLOTS_SHARED: Slots = Slots::new();
    let rounds = if cfg!(miri) { 20 } else { 2000 };
    std::thread::scope(|s| {
        for t in 0..4u64 {
            s.spawn(move || {
                for r in 0..rounds {
                    let mut owned = SLOTS_SHARED.claim_for(1).unwrap();
                    owned.held().thread = t * 1_000_000 + r;
                    std::hint::spin_loop();
                    assert_eq!(owned.held().thread, t * 1_000_000 + r);
                    owned.free();
                }
            });
        }
    });
    assert_eq!(SLOTS_SHARED.free_count(), SLOTS);
}

#[test]
fn a_kept_projection_is_reused_whole() {
    let fresh = Layout::new(5, 256 * 1024, 100).unwrap();
    assert_eq!(Layout::reuse(5, fresh.pages, 100), Some(fresh));
    // Plus grande : la pile prend le surplus, bloc et messages au-dessus.
    let big = Layout::new(5, 1 << 20, 100).unwrap();
    let reused = Layout::reuse(5, big.pages, 100).unwrap();
    assert_eq!(reused, big);
    // Trop petite pour un bloc et des messages : refusée.
    assert_eq!(Layout::reuse(5, 2, 100), None);
    assert_eq!(Layout::reuse(5, u64::MAX, 100), None);
}

#[test]
fn a_claim_prefers_a_kept_projection_that_fits() {
    let slots = Slots::new();
    let mut a = slots.claim_for(10).unwrap();
    let mut b = slots.claim_for(10).unwrap();
    let (ia, ib) = (a.index(), b.index());
    a.held().pages = 8;
    a.held().memory = 3;
    b.held().pages = 40;
    b.held().memory = 4;
    a.free();
    b.free();
    // Une projection gardée assez grande d'abord.
    let mut c = slots.claim_for(30).unwrap();
    assert_eq!((c.index(), c.held().pages, c.held().memory), (ib, 40, 4));
    // Sinon une place vide (ni `ia` ni `ib`).
    let mut d = slots.claim_for(30).unwrap();
    assert!(d.index() != ia && d.index() != ib);
    assert_eq!(*d.held(), Held::default());
    // La projection de `ia` sert à une demande qu'elle contient.
    let mut e = slots.claim_for(8).unwrap();
    assert_eq!(e.index(), ia);
    assert_eq!(e.held().pages, 8);
}

#[test]
fn when_only_too_small_projections_are_left_one_is_taken_anyway() {
    let slots = Slots::new();
    let all: Vec<_> = (0..SLOTS).map(|_| slots.claim_for(1).unwrap()).collect();
    for mut o in all {
        o.held().pages = 4;
        o.held().memory = 9;
        o.free();
    }
    // Le demandeur rendra la petite projection avant d'en faire une.
    let mut o = slots.claim_for(100).unwrap();
    assert_eq!(o.held().pages, 4);
}

#[test]
fn guard_pages_are_recognised() {
    assert_eq!(guard_slot(SLOT_BASE), Some(0));
    assert_eq!(guard_slot(SLOT_BASE + PAGE - 1), Some(0));
    assert_eq!(guard_slot(SLOT_BASE + PAGE), None);
    let l = Layout::new(7, 4096, 0).unwrap();
    assert_eq!(guard_slot(l.guard + 8), Some(7));
    assert_eq!(guard_slot(l.mapped), None);
    assert_eq!(guard_slot(SLOT_BASE - 1), None);
    assert_eq!(guard_slot(SLOT_BASE + SLOTS as u64 * SLOT_BYTES), None);
    assert_eq!(guard_slot(u64::MAX), None);
}
