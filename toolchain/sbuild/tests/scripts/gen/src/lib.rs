//! Bibliothèque dont une part vient du script de construction.
#![no_std]

include!(concat!(env!("OUT_DIR"), "/carres.rs"));

/// La limite lue par le script.
pub const LIMIT: &str = env!("SCRIPTS_GEN_LIMIT");

cfg_if::cfg_if! {
    if #[cfg(scripts_gen)] {
        /// Vrai : le script a posé `scripts_gen`.
        pub const FROM_SCRIPT: bool = true;
    } else {
        /// Faux : le script n'a pas tourné.
        pub const FROM_SCRIPT: bool = false;
    }
}

/// Somme des carrés retenus, plus la table de la cible.
#[must_use]
pub fn total() -> u32 {
    let mut t = [0u32; 4];
    let n = scripts_outil::squares(4, &mut t);
    SQUARES.iter().sum::<u32>() + t[..n].iter().sum::<u32>()
}
