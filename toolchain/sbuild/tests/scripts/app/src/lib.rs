//! Le haut de l'espace : ce que les scripts ont dit.
#![no_std]

/// Ce que le script de `app` a lu.
pub const SEEN: &str = env!("SCRIPTS_APP");

/// Le total de `gen`, doublé avec `double`.
#[must_use]
pub fn value() -> u32 {
    let v = scripts_gen::total();
    if cfg!(feature = "double") { v * 2 } else { v }
}
