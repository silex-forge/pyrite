#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use super::*;
use basalte_elf::pie::Tls;

/// Les mêmes positions que le chargeur de Basalte, pour toute forme de
/// segment : le fil initial (posé par Basalte) et les autres (posés ici)
/// lisent leurs variables au même écart.
#[test]
fn layout_matches_basalte() {
    for align in [1u64, 2, 8, 16, 32, 64, 4096] {
        for vaddr in [0u64, 1, 8, 0x1234, 0x10_0007] {
            for mem_size in [0u64, 1, 7, 8, 24, 100, 4095, 4096, 5000] {
                let ours = Template {
                    vaddr,
                    file_size: mem_size / 2,
                    mem_size,
                    align,
                };
                let theirs = Tls {
                    vaddr,
                    file_size: mem_size / 2,
                    mem_size,
                    align,
                };
                assert_eq!(ours.offset(), theirs.offset(), "{ours:?}");
                assert_eq!(ours.thread_pointer(), theirs.thread_pointer(), "{ours:?}");
                assert_eq!(ours.block_size(), theirs.block_size(), "{ours:?}");
                // La règle de l'éditeur de liens : tp − offset ≡ vaddr.
                let tp = 0x40_0000 + ours.thread_pointer();
                assert_eq!((tp - ours.offset()) % align, vaddr % align);
                assert_eq!(tp % align.max(16), 0);
            }
        }
    }
}

fn phdr(kind: u32, vaddr: u64, file: u64, mem: u64, align: u64) -> Vec<u8> {
    let mut h = vec![0u8; PHDR_BYTES];
    h[..4].copy_from_slice(&kind.to_le_bytes());
    h[16..24].copy_from_slice(&vaddr.to_le_bytes());
    h[32..40].copy_from_slice(&file.to_le_bytes());
    h[40..48].copy_from_slice(&mem.to_le_bytes());
    h[48..56].copy_from_slice(&align.to_le_bytes());
    h
}

#[test]
fn finds_the_tls_segment() {
    let mut phdrs = phdr(1, 0, 0x1000, 0x1000, 0x1000);
    phdrs.extend(phdr(7, 0x2010, 8, 24, 8));
    phdrs.extend(phdr(0x6474_e551, 0, 0, 0, 16));
    assert_eq!(
        Template::from_program_headers(&phdrs),
        Some(Template {
            vaddr: 0x2010,
            file_size: 8,
            mem_size: 24,
            align: 8
        })
    );
    assert_eq!(Template::from_program_headers(&phdrs[..PHDR_BYTES]), None);
    // Alignement 0 vaut 1.
    let zero = phdr(7, 0, 0, 4, 0);
    assert_eq!(Template::from_program_headers(&zero).unwrap().align, 1);
}

#[test]
fn refuses_an_unsound_segment() {
    for bad in [
        phdr(7, 0, 9, 8, 8),            // .tdata plus grande que le tout
        phdr(7, 0, 0, 8, 3),            // pas une puissance de deux
        phdr(7, 0, 0, 8, 8192),         // trop aligné
        phdr(7, 0, 0, MAX_SIZE + 1, 8), // trop grand
        phdr(7, u64::MAX, 0, 8, 8),     // déborde
    ] {
        assert_eq!(Template::from_program_headers(&bad), None);
    }
}

#[test]
fn writes_a_block() {
    let t = Template {
        vaddr: 0x2010,
        file_size: 4,
        mem_size: 12,
        align: 8,
    };
    let mut block = vec![0xAAu8; 4096];
    let tp = t
        .write_block(&mut block, 0x7000_0000, b"abcd", (0x5000, 0x40))
        .unwrap();
    assert_eq!(tp, 0x7000_0000 + t.thread_pointer());
    let start = (t.thread_pointer() - t.offset()) as usize;
    assert_eq!(&block[start..start + 4], b"abcd");
    assert!(block[start + 4..start + 12].iter().all(|&b| b == 0));
    let tcb = t.thread_pointer() as usize;
    let words: Vec<u64> = block[tcb..tcb + 32]
        .chunks(8)
        .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(words, vec![tp, 0x5000, 0x40, 0]);
    // Au-delà du bloc : rien de touché.
    assert!(block[tcb + 32..].iter().all(|&b| b == 0xAA));
}

#[test]
fn refuses_a_short_block_or_wrong_tdata() {
    let t = Template {
        vaddr: 0,
        file_size: 4,
        mem_size: 4,
        align: 4,
    };
    let mut short = vec![0xAAu8; t.block_size() as usize - 1];
    assert_eq!(t.write_block(&mut short, 0, b"abcd", (0, 0)), None);
    assert!(short.iter().all(|&b| b == 0xAA));
    let mut block = vec![0u8; 4096];
    assert_eq!(t.write_block(&mut block, 0, b"abc", (0, 0)), None);
}
