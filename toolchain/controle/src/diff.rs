//! `repro-diff` : deux ELF qui devraient être identiques, comparés pièce
//! par pièce — en-tête, segments, sections (adresse, taille, contenu),
//! symboles, relocations. Chaque différence est une ligne qui nomme ce
//! qu'elle touche ; deux fichiers identiques à l'octet n'en ont aucune.

use std::collections::BTreeMap;

use object::{Object, ObjectSection, ObjectSegment, ObjectSymbol, RelocationTarget, SectionIndex};

use crate::symbols::readable;

fn parse<'a>(elf: &'a [u8], which: &str) -> Result<object::File<'a>, String> {
    object::File::parse(elf).map_err(|e| format!("{which} : ELF illisible : {e}"))
}

/// Symboles définis d'une section, triés par adresse.
fn symbols_of(file: &object::File, section: SectionIndex) -> Vec<(u64, String)> {
    let mut all: Vec<(u64, String)> = file
        .symbols()
        .filter(|s| s.section_index() == Some(section) && s.is_definition())
        .filter_map(|s| Some((s.address(), readable(s.name().ok()?))))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    all.sort();
    all
}

/// « symbole+décalage » de l'adresse, ou l'adresse seule.
fn locate(symbols: &[(u64, String)], address: u64) -> String {
    match symbols.partition_point(|(a, _)| *a <= address) {
        0 => format!("{address:#x}"),
        n => format!(
            "{address:#x} ({}+{:#x})",
            symbols[n - 1].1,
            address - symbols[n - 1].0
        ),
    }
}

fn segments(file: &object::File) -> Vec<String> {
    file.segments()
        .map(|s| {
            let (offset, size) = s.file_range();
            format!(
                "{:#x} taille {:#x} en mémoire, {:#x} octets du fichier à {:#x}, {:?}",
                s.address(),
                s.size(),
                size,
                offset,
                s.flags()
            )
        })
        .collect()
}

fn relocations(file: &object::File, section: &object::Section<'_, '_>) -> BTreeMap<u64, String> {
    section
        .relocations()
        .map(|(offset, r)| {
            let target = match r.target() {
                RelocationTarget::Symbol(i) => file
                    .symbol_by_index(i)
                    .ok()
                    .and_then(|s| s.name().ok().map(readable))
                    .unwrap_or_else(|| format!("symbole {}", i.0)),
                RelocationTarget::Section(i) => file
                    .section_by_index(i)
                    .ok()
                    .and_then(|s| s.name().ok().map(str::to_string))
                    .unwrap_or_else(|| format!("section {}", i.0)),
                RelocationTarget::Absolute => "absolu".to_string(),
                _ => "?".to_string(),
            };
            (
                offset,
                format!("{:?} vers {target}{:+}", r.flags(), r.addend()),
            )
        })
        .collect()
}

/// Les différences entre les ELF `a` et `b`.
pub fn diff(a: &[u8], b: &[u8]) -> Result<Vec<String>, String> {
    let (fa, fb) = (parse(a, "a")?, parse(b, "b")?);
    if a == b {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    if fa.entry() != fb.entry() {
        out.push(format!(
            "en-tête : entrée {:#x} dans a, {:#x} dans b",
            fa.entry(),
            fb.entry()
        ));
    }
    if (fa.kind(), fa.architecture()) != (fb.kind(), fb.architecture()) {
        out.push(format!(
            "en-tête : {:?} {:?} dans a, {:?} {:?} dans b",
            fa.kind(),
            fa.architecture(),
            fb.kind(),
            fb.architecture()
        ));
    }
    let (sa, sb) = (segments(&fa), segments(&fb));
    for n in 0..sa.len().max(sb.len()) {
        let (x, y) = (sa.get(n), sb.get(n));
        if x != y {
            let show = |s: Option<&String>| s.cloned().unwrap_or_else(|| "absent".to_string());
            out.push(format!(
                "segment {n} : {} dans a, {} dans b",
                show(x),
                show(y)
            ));
        }
    }

    let named = |f: &object::File<'_>| -> BTreeMap<String, SectionIndex> {
        f.sections()
            .filter_map(|s| Some((s.name().ok()?.to_string(), s.index())))
            .collect()
    };
    let (na, nb) = (named(&fa), named(&fb));
    for name in na.keys().filter(|n| !nb.contains_key(*n)) {
        out.push(format!("section {name} : seulement dans a"));
    }
    for name in nb.keys().filter(|n| !na.contains_key(*n)) {
        out.push(format!("section {name} : seulement dans b"));
    }
    for (name, &ia) in &na {
        let Some(&ib) = nb.get(name) else { continue };
        let (xa, xb) = (
            fa.section_by_index(ia).unwrap(),
            fb.section_by_index(ib).unwrap(),
        );
        if xa.address() != xb.address() {
            out.push(format!(
                "section {name} : adresse {:#x} dans a, {:#x} dans b",
                xa.address(),
                xb.address()
            ));
        }
        if xa.size() != xb.size() {
            out.push(format!(
                "section {name} : taille {:#x} dans a, {:#x} dans b",
                xa.size(),
                xb.size()
            ));
        }
        if let (Ok(da), Ok(db)) = (xa.data(), xb.data()) {
            let differing: Vec<usize> = (0..da.len().min(db.len()))
                .filter(|&i| da[i] != db[i])
                .collect();
            if let Some(&first) = differing.first() {
                let symbols = symbols_of(&fa, ia);
                out.push(format!(
                    "section {name} : {} octets diffèrent, le premier à {}",
                    differing.len(),
                    locate(&symbols, xa.address() + first as u64)
                ));
            }
        }
        let (ra, rb) = (relocations(&fa, &xa), relocations(&fb, &xb));
        for offset in ra
            .keys()
            .chain(rb.keys())
            .collect::<std::collections::BTreeSet<_>>()
        {
            let (x, y) = (ra.get(offset), rb.get(offset));
            if x != y {
                let show = |s: Option<&String>| s.cloned().unwrap_or_else(|| "aucune".to_string());
                out.push(format!(
                    "relocation de {name} à {offset:#x} : {} dans a, {} dans b",
                    show(x),
                    show(y)
                ));
            }
        }
    }

    let table = |f: &object::File<'_>| -> BTreeMap<String, (u64, u64)> {
        f.symbols()
            .filter(|s| s.is_definition())
            .filter_map(|s| Some((s.name().ok()?.to_string(), (s.address(), s.size()))))
            .filter(|(n, _)| !n.is_empty())
            .collect()
    };
    let (ta, tb) = (table(&fa), table(&fb));
    for (name, x) in &ta {
        match tb.get(name) {
            None => out.push(format!("symbole {} : seulement dans a", readable(name))),
            Some(y) if x != y => out.push(format!(
                "symbole {} : {:#x} taille {:#x} dans a, {:#x} taille {:#x} dans b",
                readable(name),
                x.0,
                x.1,
                y.0,
                y.1
            )),
            Some(_) => {}
        }
    }
    for name in tb.keys().filter(|n| !ta.contains_key(*n)) {
        out.push(format!("symbole {} : seulement dans b", readable(name)));
    }
    if out.is_empty() {
        out.push("fichiers différents, sans différence dans ce que repro-diff compare".to_string());
    }
    Ok(out)
}
