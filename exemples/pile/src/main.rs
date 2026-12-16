//! Programme `std` pour Silex dont un fil déborde de sa pile.
//!
//! La pile de chaque fil a sous elle une page de garde jamais projetée :
//! la récursion sans fin y fait une faute de page, qui arrête le
//! fil au lieu de laisser la pile écraser la mémoire voisine. Le relais de
//! faute du fil (appel 32 de Basalte, sur sa pile de secours) reconnaît la
//! garde, écrit `thread '<unknown>' has overflowed its stack` et `fatal
//! runtime error: stack overflow, aborting`, puis le processus finit comme
//! un `abort`.
//!
//! Le scénario `std-pile` attend `std: overflowing a thread's stack`, les
//! deux lignes du relais, puis `init: check std failed`, et refuse
//! `std: survived the overflow` et toute panique.

use std::hint::black_box;
use std::thread;

/// Récursion sans fin (la condition, opaque pour l'optimiseur, est
/// toujours vraie), avec un cadre qu'il ne peut retirer.
fn deeper(depth: u64) -> u64 {
    let frame = black_box([depth; 64]);
    if black_box(true) {
        deeper(depth + 1).wrapping_add(frame[(depth % 64) as usize])
    } else {
        0
    }
}

fn main() {
    println!("overflowing a thread's stack");
    let handle = thread::Builder::new()
        .stack_size(64 * 1024)
        .spawn(|| deeper(0))
        .expect("spawn");
    let result = handle.join();
    println!("survived the overflow: {result:?}");
}
