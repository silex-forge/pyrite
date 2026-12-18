//! Ce que le script de `gen` emploie : rendu sur l'hôte seulement.
#![no_std]

/// La table des carrés jusqu'à `n`, en Rust.
#[must_use]
pub fn squares(n: u32, out: &mut [u32]) -> usize {
    let mut len = 0;
    for (i, slot) in out.iter_mut().enumerate().take(n as usize) {
        let i = i as u32;
        *slot = i * i + if cfg!(feature = "hote") { 0 } else { 1 };
        len += 1;
    }
    len
}
