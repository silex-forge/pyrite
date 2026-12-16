//! Découpe d'un texte en lignes du journal du noyau.
//!
//! Basalte écrit une ligne par appel `log_write`, de 1 à [`LINE_MAX`]
//! octets ; un saut de ligne final est retiré, tout autre octet hors de
//! l'ASCII imprimable devient `?`. La sortie standard de `std` arrive ici
//! par morceaux quelconques (ligne entière par `LineWriter`, ou non
//! tamponnée pour `stderr`) : [`next_piece`] dit combien d'octets envoyer
//! au prochain appel et combien en consommer.

/// Octets d'une ligne du journal, au plus (`LOG_LINE_MAX` de Basalte).
pub const LINE_MAX: usize = 120;

/// Le prochain appel au journal pour un texte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Octets à envoyer (début du texte) : 0 seulement pour un texte vide,
    /// jamais plus de [`LINE_MAX`].
    pub send: usize,
    /// Octets du texte que l'appel couvre : `send`, ou `send + 1` quand le
    /// saut de ligne qui suit une ligne pleine est absorbé.
    pub consumed: usize,
}

/// Le prochain morceau de `text` :
/// - jusqu'au premier saut de ligne compris, s'il tient dans une ligne ;
/// - une ligne pleine suivie d'un saut : la ligne est envoyée sans le saut,
///   que le noyau aurait retiré, et le saut est consommé avec elle ;
/// - sinon (pas de saut dans les `LINE_MAX + 1` premiers octets), au plus
///   `LINE_MAX` octets : une ligne trop longue est coupée en lignes pleines.
pub fn next_piece(text: &[u8]) -> Piece {
    // Un saut parmi les `LINE_MAX + 1` premiers octets : la position est
    // donc au plus `LINE_MAX`, et les sommes ci-dessous ne débordent pas.
    match text
        .iter()
        .take(LINE_MAX.saturating_add(1))
        .position(|&b| b == b'\n')
    {
        Some(at) if at < LINE_MAX => {
            let send = at.saturating_add(1);
            Piece {
                send,
                consumed: send,
            }
        }
        Some(at) => Piece {
            send: at,
            consumed: at.saturating_add(1),
        },
        None => {
            let send = text.len().min(LINE_MAX);
            Piece {
                send,
                consumed: send,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(send: usize, consumed: usize) -> Piece {
        Piece { send, consumed }
    }

    #[test]
    fn empty_text_sends_nothing() {
        assert_eq!(next_piece(b""), piece(0, 0));
    }

    #[test]
    fn a_line_goes_with_its_newline() {
        assert_eq!(next_piece(b"abc\n"), piece(4, 4));
        assert_eq!(next_piece(b"a\nb\n"), piece(2, 2));
        assert_eq!(next_piece(b"\n"), piece(1, 1));
    }

    #[test]
    fn text_without_newline_is_sent_as_is() {
        assert_eq!(next_piece(b"abc"), piece(3, 3));
    }

    #[test]
    fn line_of_max_minus_one_with_newline_fits() {
        let mut text = [b'x'; LINE_MAX];
        text[LINE_MAX - 1] = b'\n';
        assert_eq!(next_piece(&text), piece(LINE_MAX, LINE_MAX));
    }

    #[test]
    fn full_line_absorbs_its_newline() {
        let mut text = [b'x'; LINE_MAX + 1];
        text[LINE_MAX] = b'\n';
        assert_eq!(next_piece(&text), piece(LINE_MAX, LINE_MAX + 1));
    }

    #[test]
    fn long_line_is_cut_into_full_lines() {
        let mut text = [b'x'; 200];
        text[150] = b'\n';
        assert_eq!(next_piece(&text), piece(LINE_MAX, LINE_MAX));
        assert_eq!(next_piece(&text[LINE_MAX..]), piece(31, 31));
    }

    /// Générateur congruentiel : essai déterministe, sans dépendance.
    fn next(seed: &mut u64) -> u64 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *seed >> 33
    }

    /// Tout texte est couvert en entier ; chaque envoi tient dans une
    /// ligne, n'est vide que pour un texte vide, ne contient un saut qu'à
    /// sa fin ; un octet absorbé est un saut ; recoller les envois et les
    /// sauts absorbés rend le texte.
    #[test]
    fn pieces_cover_any_text() {
        let cases = if cfg!(miri) { 40 } else { 4000 };
        let mut seed = 7;
        for _ in 0..cases {
            let len = (next(&mut seed) % 400) as usize;
            let text: Vec<u8> = (0..len)
                .map(|_| match next(&mut seed) % 8 {
                    0 => b'\n',
                    1 => 0xC3,
                    _ => b'a',
                })
                .collect();
            let mut rest = &text[..];
            let mut rebuilt = Vec::new();
            while !rest.is_empty() {
                let p = next_piece(rest);
                assert!((1..=LINE_MAX).contains(&p.send), "{p:?}");
                assert!(p.consumed == p.send || p.consumed == p.send + 1);
                let sent = &rest[..p.send];
                assert!(!sent[..p.send - 1].contains(&b'\n'));
                rebuilt.extend_from_slice(sent);
                if p.consumed > p.send {
                    assert_eq!(rest[p.send], b'\n');
                    rebuilt.push(b'\n');
                }
                rest = &rest[p.consumed..];
            }
            assert_eq!(rebuilt, text);
        }
    }
}
