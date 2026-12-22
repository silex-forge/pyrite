//! `repro-diff` sur des paires fabriquées : chaque différence est nommée
//! par ce qu'elle touche.

use object::write::{Object, Relocation, Symbol, SymbolSection};
use object::{
    Architecture, BinaryFormat, Endianness, RelocationEncoding, RelocationFlags, RelocationKind,
    SectionKind, SymbolFlags, SymbolKind, SymbolScope,
};
use pyrite_controle::diff::diff;

struct Spec<'a> {
    functions: Vec<(&'a str, Vec<u8>)>,
    data: Vec<u8>,
    /// Relocation dans `.text` à ce décalage, vers la fonction nommée.
    relocation: Option<(u64, &'a str)>,
}

fn base() -> Spec<'static> {
    Spec {
        functions: vec![
            ("un", vec![0x55, 0x5d, 0xc3]),
            ("deux", vec![0x90, 0x90, 0xc3, 0x00, 0x00, 0x00, 0x00]),
        ],
        data: b"donnees".to_vec(),
        relocation: Some((6, "un")),
    }
}

fn elf(spec: &Spec) -> Vec<u8> {
    let mut obj = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let text = obj.section_id(object::write::StandardSection::Text);
    let mut ids = Vec::new();
    for (name, code) in &spec.functions {
        let offset = obj.append_section_data(text, code, 1);
        ids.push((
            *name,
            obj.add_symbol(Symbol {
                name: name.as_bytes().to_vec(),
                value: offset,
                size: code.len() as u64,
                kind: SymbolKind::Text,
                scope: SymbolScope::Linkage,
                weak: false,
                section: SymbolSection::Section(text),
                flags: SymbolFlags::None,
            }),
        ));
    }
    let data = obj.add_section(Vec::new(), b".data".to_vec(), SectionKind::Data);
    obj.append_section_data(data, &spec.data, 1);
    if let Some((offset, target)) = spec.relocation {
        let symbol = ids.iter().find(|(n, _)| *n == target).unwrap().1;
        obj.add_relocation(
            text,
            Relocation {
                offset,
                symbol,
                addend: -4,
                flags: RelocationFlags::Generic {
                    kind: RelocationKind::Relative,
                    encoding: RelocationEncoding::Generic,
                    size: 32,
                },
            },
        )
        .unwrap();
    }
    obj.write().unwrap()
}

fn differences(a: &Spec, b: &Spec) -> Vec<String> {
    diff(&elf(a), &elf(b)).unwrap()
}

fn mentions(found: &[String], words: &[&str]) {
    assert!(
        found.iter().any(|d| words.iter().all(|w| d.contains(w))),
        "aucune différence avec {words:?} dans {found:#?}"
    );
}

#[test]
fn identiques() {
    assert!(differences(&base(), &base()).is_empty());
}

#[test]
fn octet_du_code_nomme_sa_fonction() {
    let mut b = base();
    b.functions[1].1[1] = 0xcc;
    let found = differences(&base(), &b);
    mentions(&found, &[".text", "deux+0x1"]);
}

#[test]
fn donnees_differentes() {
    let mut b = base();
    b.data = b"DONNEES".to_vec();
    let found = differences(&base(), &b);
    mentions(&found, &[".data", "0x0"]);
}

#[test]
fn symbole_en_plus() {
    let mut b = base();
    b.functions.push(("trois", vec![0xc3]));
    let found = differences(&base(), &b);
    mentions(&found, &["trois", "seulement dans b"]);
}

#[test]
fn relocation_vers_une_autre_cible() {
    let mut b = base();
    b.relocation = Some((6, "deux"));
    let found = differences(&base(), &b);
    mentions(&found, &["relocation", ".text", "un", "deux"]);
}

#[test]
fn taille_de_section() {
    let mut b = base();
    b.data = b"donnees en plus".to_vec();
    let found = differences(&base(), &b);
    mentions(&found, &[".data", "taille"]);
}

#[test]
fn pas_un_elf() {
    assert!(diff(b"a", b"b").is_err());
}
