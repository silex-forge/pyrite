//! C.
#![no_std]

/// Deux.
pub fn c() -> u32 {
    essai_b::b() + 1
}

#[cfg(test)]
mod tests {
    #[test]
    fn un_de_plus() {
        assert_eq!(super::c(), essai_b::b() + 1);
    }
}
