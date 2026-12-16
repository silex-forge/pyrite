//! Découpe de la sortie standard en lignes du journal du noyau.
//!
//! Basalte écrit une ligne par appel `log_write`, de 0 à [`LINE_MAX`]
//! octets ; tout octet hors de l'ASCII imprimable devient `?`. La sortie
//! de `std` arrive par morceaux quelconques : `eprintln!("a {x}")` fait
//! trois écritures (`a `, `x`, le saut). [`LineBuffer`] les rassemble et
//! ne rend au journal que des lignes entières :
//!
//! - un saut de ligne finit la ligne (rendue sans lui ; une ligne vide
//!   reste une ligne) ;
//! - une ligne de [`LINE_MAX`] octets sans saut est rendue pleine, et un
//!   saut qui la suit aussitôt est absorbé (pas de ligne vide en plus) ;
//! - [`LineBuffer::flush`] rend un reste sans saut (fin du processus,
//!   `flush` explicite).

/// Octets d'une ligne du journal, au plus (`LOG_LINE_MAX` de Basalte).
pub const LINE_MAX: usize = 120;

/// Une ligne en cours, sans allocation.
#[derive(Debug)]
pub struct LineBuffer {
    bytes: [u8; LINE_MAX],
    len: usize,
    /// La dernière ligne rendue était pleine : un saut qui suit aussitôt
    /// lui appartient.
    cut: bool,
}

impl Default for LineBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LineBuffer {
    /// Aucune ligne en cours.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            bytes: [0; LINE_MAX],
            len: 0,
            cut: false,
        }
    }

    /// Ajoute `text` ; rend à `emit` chaque ligne finie, sans son saut.
    /// La première erreur de `emit` est rendue ; la ligne fautive est
    /// perdue, le reste de `text` n'est pas lu.
    ///
    /// # Errors
    ///
    /// Celle de `emit`.
    pub fn push<E>(
        &mut self,
        text: &[u8],
        emit: &mut impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        for &byte in text {
            let cut = core::mem::take(&mut self.cut);
            if byte == b'\n' {
                if cut && self.len == 0 {
                    continue;
                }
                self.emit(emit)?;
                continue;
            }
            if let Some(slot) = self.bytes.get_mut(self.len) {
                *slot = byte;
                self.len = self.len.saturating_add(1);
            }
            if self.len == LINE_MAX {
                self.emit(emit)?;
                self.cut = true;
            }
        }
        Ok(())
    }

    /// Rend le reste sans saut, s'il y en a un.
    ///
    /// # Errors
    ///
    /// Celle de `emit`.
    pub fn flush<E>(&mut self, emit: &mut impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
        self.cut = false;
        if self.len == 0 {
            return Ok(());
        }
        self.emit(emit)
    }

    fn emit<E>(&mut self, emit: &mut impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
        let line = self.bytes.get(..self.len).unwrap_or(&[]);
        let result = emit(line);
        self.len = 0;
        result
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

    use super::*;

    /// Lignes rendues pour ces écritures successives, puis `flush`.
    fn lines(writes: &[&[u8]]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut buffer = LineBuffer::new();
        let mut emit = |line: &[u8]| -> Result<(), ()> {
            out.push(line.to_vec());
            Ok(())
        };
        for write in writes {
            buffer.push(write, &mut emit).unwrap_or(());
        }
        buffer.flush(&mut emit).unwrap_or(());
        out
    }

    fn owned(lines: &[&[u8]]) -> Vec<Vec<u8>> {
        lines.iter().map(|l| l.to_vec()).collect()
    }

    #[test]
    fn pieces_of_one_line_make_one_line() {
        // `eprintln!("FAILED {why}")` : trois écritures, une ligne.
        assert_eq!(
            lines(&[b"FAILED ", b"read: not found", b"\n"]),
            owned(&[b"FAILED read: not found"])
        );
    }

    #[test]
    fn newlines_end_lines_and_empty_lines_stay() {
        assert_eq!(lines(&[b"a\nb\n"]), owned(&[b"a", b"b"]));
        assert_eq!(lines(&[b"\n"]), owned(&[b""]));
        assert_eq!(lines(&[b"a\n\nb\n"]), owned(&[b"a", b"", b"b"]));
    }

    #[test]
    fn flush_gives_the_rest() {
        assert_eq!(lines(&[b"abc"]), owned(&[b"abc"]));
        assert_eq!(lines(&[]), owned(&[]));
    }

    #[test]
    fn a_full_line_absorbs_the_newline_after_it() {
        let mut text = vec![b'x'; LINE_MAX];
        text.push(b'\n');
        assert_eq!(lines(&[&text]), vec![vec![b'x'; LINE_MAX]]);
        // Le saut peut venir à l'écriture suivante.
        assert_eq!(
            lines(&[&text[..LINE_MAX], b"\n", b"y\n"]),
            vec![vec![b'x'; LINE_MAX], b"y".to_vec()]
        );
    }

    #[test]
    fn a_long_line_is_cut_into_full_lines() {
        let mut text = vec![b'x'; 150];
        text.push(b'\n');
        assert_eq!(lines(&[&text]), vec![vec![b'x'; LINE_MAX], vec![b'x'; 30]]);
    }

    #[test]
    fn an_error_is_returned() {
        let mut buffer = LineBuffer::new();
        let mut emit = |_: &[u8]| -> Result<(), u8> { Err(7) };
        assert_eq!(buffer.push(b"ab", &mut emit), Ok(()));
        assert_eq!(buffer.push(b"\n", &mut emit), Err(7));
        assert_eq!(buffer.flush(&mut emit), Ok(()));
    }

    /// Générateur congruentiel : essai déterministe, sans dépendance.
    fn next(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed >> 33
    }

    /// Quel que soit le découpage des écritures : chaque ligne tient dans
    /// le journal et n'a pas de saut ; les lignes, recollées par des sauts
    /// (sauf après une ligne pleine), rendent le texte.
    #[test]
    fn any_split_gives_the_same_lines() {
        let cases = if cfg!(miri) { 30 } else { 3000 };
        let mut seed = 7;
        for _ in 0..cases {
            let len = (next(&mut seed) % 400) as usize;
            let text: Vec<u8> = (0..len)
                .map(|_| {
                    if next(&mut seed).is_multiple_of(6) {
                        b'\n'
                    } else {
                        b'a'
                    }
                })
                .collect();
            let whole = lines(&[&text]);
            let mut writes = Vec::new();
            let mut rest = &text[..];
            while !rest.is_empty() {
                let n = ((next(&mut seed) % 9) as usize + 1).min(rest.len());
                writes.push(&rest[..n]);
                rest = &rest[n..];
            }
            assert_eq!(lines(&writes), whole);
            for line in &whole {
                assert!(line.len() <= LINE_MAX && !line.contains(&b'\n'));
            }
        }
    }
}
