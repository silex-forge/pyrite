//! `silex-as` contre GNU as : chaque fichier de `corpus/` (le texte que
//! Cranelift écrit pour les blocs `asm!` et `global_asm!` de Basalte, et
//! des cas variés) assemblé par les deux ; mêmes sections (nom, type,
//! drapeaux, alignement, taille, octets), mêmes symboles (liaison, type,
//! visibilité, section, valeur, taille) et mêmes relocations (décalage,
//! type, cible, ajout). Une cible locale est comparée par sa section et
//! son décalage : GNU as vise le symbole de la section, comme `silex-as`,
//! mais rien ne l'impose.
//!
//! GNU as est exigé (binutils) : sans lui, l'essai échoue.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use object::elf;
use object::read::elf::{ElfFile64, SectionHeader, Sym};
use object::{Object, ObjectSection, ObjectSymbol, RelocationTarget};

#[derive(Debug, PartialEq, Eq)]
struct Summary {
    sections: BTreeMap<String, (u32, u64, u64, u64, Vec<u8>)>,
    symbols: BTreeMap<String, (u8, u8, u8, String, u64, u64)>,
    relocs: BTreeMap<String, Vec<(u64, u32, String, i64)>>,
}

fn summarize(bytes: &[u8]) -> Summary {
    let file = ElfFile64::<object::Endianness>::parse(bytes).expect("ELF lisible");
    let endian = file.endian();
    let mut sections = BTreeMap::new();
    let mut relocs = BTreeMap::new();
    for s in file.sections() {
        let name = s.name().unwrap_or("").to_string();
        let h = s.elf_section_header();
        let kind = h.sh_type(endian);
        if matches!(
            kind,
            elf::SHT_NULL | elf::SHT_SYMTAB | elf::SHT_STRTAB | elf::SHT_RELA
        ) {
            continue;
        }
        let has_reloc = s.relocations().next().is_some();
        // Les notes de propriétés x86 de GNU as (`-mx86-used-note`) ne
        // disent que les jeux d'instructions employés : pas écrites.
        if name == ".note.gnu.property" {
            continue;
        }
        if s.size() == 0 && !has_reloc && name != ".text.divers" {
            // GNU as crée toujours `.text`, `.data` et `.bss`, même vides.
            continue;
        }
        let data = if kind == elf::SHT_NOBITS {
            Vec::new()
        } else {
            s.data().unwrap_or(&[]).to_vec()
        };
        sections.insert(
            name.clone(),
            (
                kind,
                h.sh_flags(endian),
                h.sh_addralign(endian),
                s.size(),
                data,
            ),
        );
        let mut list = Vec::new();
        for (offset, r) in s.relocations() {
            let RelocationTarget::Symbol(idx) = r.target() else {
                panic!("cible de relocation")
            };
            let sym = file.symbol_by_index(idx).expect("symbole");
            let (target, addend) = if sym.is_global() || sym.is_undefined() || sym.is_weak() {
                (sym.name().unwrap_or("").to_string(), r.addend())
            } else {
                let sec = file
                    .section_by_index(sym.section_index().expect("section"))
                    .expect("section");
                (
                    format!("§{}", sec.name().unwrap_or("")),
                    r.addend() + sym.address() as i64,
                )
            };
            let object::RelocationFlags::Elf { r_type } = r.flags() else {
                panic!("type")
            };
            list.push((offset, r_type, target, addend));
        }
        list.sort();
        relocs.insert(name, list);
    }
    let mut symbols = BTreeMap::new();
    let table = file.elf_symbol_table();
    for sym in file.symbols() {
        let name = sym.name().unwrap_or("").to_string();
        // GNU as ajoute `_GLOBAL_OFFSET_TABLE_` (indéfini, sans relocation
        // qui le vise) dès qu'il voit un opérateur des variables locales
        // des fils (`@tpoff`) : `silex-as` ne l'écrit pas.
        if name.is_empty() || name.starts_with(".L") || name == "_GLOBAL_OFFSET_TABLE_" {
            continue;
        }
        let raw = table.symbol(sym.index()).expect("symbole");
        if matches!(raw.st_type(), elf::STT_SECTION | elf::STT_FILE) {
            continue;
        }
        let section = match sym.section_index() {
            Some(i) => file
                .section_by_index(i)
                .expect("section")
                .name()
                .unwrap_or("")
                .to_string(),
            None if raw.st_shndx(endian) == elf::SHN_ABS => "*ABS*".into(),
            None => "*UND*".into(),
        };
        symbols.insert(
            name,
            (
                raw.st_bind(),
                raw.st_type(),
                raw.st_visibility(),
                section,
                sym.address(),
                sym.size(),
            ),
        );
    }
    Summary {
        sections,
        symbols,
        relocs,
    }
}

fn gnu_as(path: &Path) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let out = dir.join(format!("{}.o", path.file_stem().unwrap().to_string_lossy()));
    let status = Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&out)
        .arg(path)
        .status()
        .expect("GNU as (binutils) est exigé pour cet essai");
    assert!(status.success(), "GNU as refuse {}", path.display());
    std::fs::read(&out).expect("objet de GNU as")
}

fn compare(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("corpus")
        .join(name);
    let text = std::fs::read_to_string(&path).expect("corpus");
    let ours = silex_as::assemble(&text).unwrap_or_else(|e| panic!("{name} : {e}"));
    let theirs = gnu_as(&path);
    let (a, b) = (summarize(&ours), summarize(&theirs));
    for (sec, x) in &b.sections {
        let y = a
            .sections
            .get(sec)
            .unwrap_or_else(|| panic!("{name} : section {sec} absente"));
        if x.4 != y.4 {
            let at =
                x.4.iter()
                    .zip(&y.4)
                    .position(|(p, q)| p != q)
                    .unwrap_or(x.4.len().min(y.4.len()));
            panic!(
                "{name} : octets de {sec} différents à {at:#x} (GNU as {:02x?}, silex-as {:02x?})",
                &x.4[at.saturating_sub(4)..(at + 12).min(x.4.len())],
                &y.4[at.saturating_sub(4)..(at + 12).min(y.4.len())]
            );
        }
        assert_eq!(x, y, "{name} : section {sec}");
    }
    assert_eq!(
        a.sections.keys().collect::<Vec<_>>(),
        b.sections.keys().collect::<Vec<_>>(),
        "{name} : sections"
    );
    assert_eq!(a.symbols, b.symbols, "{name} : symboles");
    assert_eq!(a.relocs, b.relocs, "{name} : relocations");
}

#[test]
fn entree_du_noyau() {
    compare("entree.s");
}

#[test]
fn usercopy_du_noyau() {
    compare("usercopy.s");
}

#[test]
fn reste_du_noyau() {
    compare("noyau.s");
}

#[test]
fn programmes_de_basalte() {
    compare("utilisateur.s");
}

#[test]
fn cas_divers() {
    compare("divers.s");
}

#[test]
fn deterministe() {
    let text =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/entree.s"))
            .unwrap();
    assert_eq!(
        silex_as::assemble(&text).unwrap(),
        silex_as::assemble(&text).unwrap()
    );
}

#[test]
fn demarrage_des_coeurs() {
    compare("demarrage.s");
}
