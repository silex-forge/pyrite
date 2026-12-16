//! Programme `std` pour Silex construit avec `panic = unwind` : une
//! panique déroule la pile, ses destructeurs passent, et `catch_unwind` ou
//! `join` la rattrapent.
//!
//! Le scénario `std-unwind` attend au journal du noyau, signées `std:` :
//! - `catch_unwind: caught "on purpose"` ;
//! - `unwinding: 3 destructors run` ;
//! - `thread panic: join gives Err "in a thread"` ;
//! - `mutex: poisoned by a panicking thread` ;
//! - `panic in a destructor while unwinding: abort expected` ;
//!
//! puis le message de `std` (`panic in a destructor during cleanup`) et la
//! fin par `abort` : `init: check std failed`. Jamais `std: survived`.

use std::panic;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

static DROPS: AtomicU64 = AtomicU64::new(0);

/// Compte ses destructions.
struct Counted;

impl Drop for Counted {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

/// Panique dans son destructeur.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("in a destructor");
    }
}

fn message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

#[inline(never)]
fn nested(depth: u32) {
    let _guard = Counted;
    if depth == 0 {
        panic!("deep");
    }
    nested(depth - 1);
}

fn main() {
    let caught = panic::catch_unwind(|| panic!("on purpose"));
    match caught {
        Err(payload) => println!("catch_unwind: caught {:?}", message(&*payload)),
        Ok(()) => println!("FAILED catch_unwind returned"),
    }

    // Trois cadres, chacun avec un `Counted` : tous détruits au déroulement.
    let _ = panic::catch_unwind(|| nested(2));
    println!(
        "unwinding: {} destructors run",
        DROPS.load(Ordering::SeqCst)
    );

    let joined = thread::spawn(|| panic!("in a thread")).join();
    match joined {
        Err(payload) => println!("thread panic: join gives Err {:?}", message(&*payload)),
        Ok(()) => println!("FAILED join gave Ok"),
    }

    let lock = Arc::new(Mutex::new(0));
    let holder = Arc::clone(&lock);
    let _ = thread::spawn(move || {
        let _held = holder.lock();
        panic!("holding the lock");
    })
    .join();
    if lock.is_poisoned() {
        println!("mutex: poisoned by a panicking thread");
    }

    println!("panic in a destructor while unwinding: abort expected");
    let _ = panic::catch_unwind(|| {
        let _bomb = Bomb;
        panic!("first");
    });
    println!("survived the double panic");
}
