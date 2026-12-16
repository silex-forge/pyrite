//! Programme `std` pour Silex dont un fil déborde de sa pile.
//!
//! La pile de chaque fil a sous elle une page de garde jamais projetée :
//! la récursion sans fin y fait une faute de page, et le noyau termine le
//! processus (cause `Fault`) au lieu de laisser la pile écraser la mémoire
//! voisine. `std` n'a pas encore de gestionnaire de faute (aucun moyen
//! pour un processus d'apprendre sa propre faute) : pas de ligne
//! `has overflowed its stack`.
//!
//! Le scénario `std-pile` attend `std: overflowing a thread's stack`, puis
//! `init: check std failed`, et refuse `std: survived the overflow` et toute
//! panique.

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
