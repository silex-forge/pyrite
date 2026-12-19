//! Édition de liens par un script avec PHDRS, à la manière du noyau
//! Basalte : `tests/noyau/noyau.o` (source `noyau.s`) lié par `wild` avec
//! les options que `rustc` passe pour le noyau, comparé à GNU ld 2.47 sur
//! les mêmes entrées (valeurs relevées une fois, écrites ici).

use std::path::{Path, PathBuf};
use std::process::Command;

const BASE: u64 = 0xffff_ffff_8000_0000;
const R: u32 = 4;
const W: u32 = 2;
const X: u32 = 1;

/// Un segment chargé : position dans le fichier, adresse, tailles, droits.
#[derive(Debug, PartialEq, Eq)]
struct Load {
    offset: u64,
    vaddr: u64,
    filesz: u64,
    memsz: u64,
    flags: u32,
}

fn u16_at(elf: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(elf[at..at + 2].try_into().unwrap()))
}

fn u32_at(elf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(elf[at..at + 4].try_into().unwrap())
}

fn u64_at(elf: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(elf[at..at + 8].try_into().unwrap())
}

fn entry(elf: &[u8]) -> u64 {
    u64_at(elf, 0x18)
}

fn loads(elf: &[u8]) -> Vec<Load> {
    let (phoff, phentsize, phnum) = (
        u64_at(elf, 0x20) as usize,
        u16_at(elf, 0x36),
        u16_at(elf, 0x38),
    );
    (0..phnum)
        .map(|n| phoff + n * phentsize)
        .filter(|&h| u32_at(elf, h) == 1)
        .map(|h| Load {
            flags: u32_at(elf, h + 4),
            offset: u64_at(elf, h + 8),
            vaddr: u64_at(elf, h + 0x10),
            filesz: u64_at(elf, h + 0x20),
            memsz: u64_at(elf, h + 0x28),
        })
        .collect()
}

/// Les sections : nom, adresse, position dans le fichier, taille.
fn sections(elf: &[u8]) -> Vec<(String, u64, usize, u64)> {
    let (shoff, shentsize, shnum, shstrndx) = (
        u64_at(elf, 0x28) as usize,
        u16_at(elf, 0x3A),
        u16_at(elf, 0x3C),
        u16_at(elf, 0x3E),
    );
    let header = |n: usize| shoff + n * shentsize;
    let strings = u64_at(elf, header(shstrndx) + 0x18) as usize;
    (1..shnum)
        .map(|n| {
            let at = strings + u32_at(elf, header(n)) as usize;
            let end = elf[at..].iter().position(|&b| b == 0).unwrap();
            (
                String::from_utf8_lossy(&elf[at..at + end]).into_owned(),
                u64_at(elf, header(n) + 0x10),
                u64_at(elf, header(n) + 0x18) as usize,
                u64_at(elf, header(n) + 0x20),
            )
        })
        .collect()
}

/// Les octets de `len` octets à l'adresse `addr` (dans une section du
/// fichier).
fn bytes_at(elf: &[u8], addr: u64, len: usize) -> &[u8] {
    let (_, start, offset, _) = sections(elf)
        .into_iter()
        .find(|(_, start, _, size)| *start <= addr && addr < start + size)
        .unwrap();
    let at = offset + (addr - start) as usize;
    &elf[at..at + len]
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/noyau")
        .join(name)
}

/// Lie `noyau.o` par `script` avec les options de `rustc` pour le noyau
/// (et `extra`) vers `name` ; rend la sortie, ou l'erreur de `wild`.
/// Chaque essai a sa sortie : les essais tournent en parallèle.
fn link(name: &str, script: &str, extra: &[&str]) -> Result<Vec<u8>, String> {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("phdrs-{name}"));
    let _ = std::fs::remove_file(&out);
    let status = Command::new(env!("CARGO_BIN_EXE_wild"))
        .args(["-flavor", "gnu"])
        .arg(fixture("noyau.o"))
        .arg("-o")
        .arg(&out)
        .args([
            "--gc-sections",
            "-z",
            "relro",
            "-z",
            "now",
            "-O1",
            "--strip-debug",
        ])
        .arg(format!("-T{}", fixture(script).display()))
        .args(extra)
        .output()
        .unwrap();
    if !status.status.success() {
        return Err(String::from_utf8_lossy(&status.stderr).into_owned());
    }
    Ok(std::fs::read(&out).unwrap())
}

#[test]
fn location_counter_before_a_segment_as_gnu_ld() {
    // Sans correctif : « Cannot move location counter backwards » (le
    // `. = ALIGN(4096)` venait après le début du segment suivant).
    let elf = link("compteur", "phdrs.ld", &[]).unwrap();
    assert_eq!(entry(&elf), BASE);
    // GNU ld : les deux premiers segments à l'identique ; le troisième
    // aux mêmes adresse et droits, sans les trois entrées réservées de
    // `.got.plt` que GNU ld ajoute (24 octets).
    assert_eq!(
        loads(&elf),
        [
            Load {
                offset: 0x1000,
                vaddr: BASE,
                filesz: 0x3143,
                memsz: 0x3143,
                flags: R | X
            },
            Load {
                offset: 0x5000,
                vaddr: BASE + 0x4000,
                filesz: 0x38,
                memsz: 0x38,
                flags: R
            },
            Load {
                offset: 0x6000,
                vaddr: BASE + 0x5000,
                filesz: 0x10,
                memsz: 0x50,
                flags: R | W
            },
        ]
    );
}

#[test]
fn kernel_script_as_gnu_ld() {
    // Sans correctif : « Missing memory offset » (sections non chargées
    // `.symtab 0 : { … }` rattachées au segment de la section d'avant),
    // puis « Cannot move location counter backwards ».
    let elf = link("noyau", "noyau.ld", &["--orphan-handling=error"]).unwrap();
    assert_eq!(entry(&elf), BASE);
    assert_eq!(
        loads(&elf),
        [
            Load {
                offset: 0x1000,
                vaddr: BASE,
                filesz: 0x5000,
                memsz: 0x5000,
                flags: R | X
            },
            Load {
                offset: 0x6000,
                vaddr: BASE + 0x5000,
                filesz: 7,
                memsz: 7,
                flags: R
            },
            Load {
                offset: 0x7000,
                vaddr: BASE + 0x6000,
                filesz: 0x10,
                memsz: 0x50,
                flags: R | W
            },
        ]
    );
    let names: Vec<String> = sections(&elf).into_iter().map(|(name, ..)| name).collect();
    // La table d'adresses globales est dans `.data` (`*(.got)`), aucune
    // PLT, ni `.comment` (/DISCARD/), ni `.debug_str` (--strip-debug).
    for absent in [".got", ".plt.got", ".comment", ".debug_str"] {
        assert!(
            !names.iter().any(|n| n == absent),
            "{absent} dans {names:?}"
        );
    }
}

#[test]
fn got_inside_data_and_direct_jump_in_rodata() {
    let elf = link("got", "noyau.ld", &[]).unwrap();
    // `_start` : `call *helper@GOTPCREL(%rip)` (ff 15 rel32), puis la
    // case de la table, dans `.data` après `value` (8 octets), contient
    // l'adresse de `helper`.
    let call = bytes_at(&elf, BASE, 6);
    assert_eq!(&call[..2], &[0xff, 0x15]);
    let rel = i32::from_le_bytes(call[2..6].try_into().unwrap());
    let slot = BASE.wrapping_add(6).wrapping_add(rel as i64 as u64);
    assert_eq!(slot, BASE + 0x6008);
    let helper = u64::from_le_bytes(bytes_at(&elf, slot, 8).try_into().unwrap());
    assert_eq!(helper, BASE + 0x3022);
    // `probe_spin` (début de `.rodata`) : `pause` (f3 90), puis un saut
    // (e9 rel32) vers lui-même, sans passer par une PLT.
    let probe = BASE + 0x5000;
    let jump = bytes_at(&elf, probe, 7);
    assert_eq!(&jump[..3], &[0xf3, 0x90, 0xe9]);
    let rel = i32::from_le_bytes(jump[3..7].try_into().unwrap());
    assert_eq!(probe.wrapping_add(7).wrapping_add(rel as i64 as u64), probe);
}
