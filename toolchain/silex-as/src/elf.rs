//! L'objet ELF relogeable x86-64, écrit par la crate `object`.

use object::write::{self, Relocation, StandardSection, SymbolId, SymbolSection};
use object::{
    Architecture, BinaryFormat, Endianness, RelocationFlags, SectionFlags, SectionKind,
    SymbolFlags, SymbolKind, SymbolScope,
};

use crate::asm::{self, Object, RelocTarget};

const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const STT_TLS: u8 = 6;

/// Écrit l'objet.
pub fn write(o: &Object) -> Result<Vec<u8>, String> {
    let mut obj = write::Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let _ = StandardSection::Text;
    let mut ids = Vec::new();
    for s in &o.sections {
        let kind = if s.kind == asm::SHT_NOBITS {
            if s.flags & asm::SHF_TLS != 0 {
                SectionKind::UninitializedTls
            } else {
                SectionKind::UninitializedData
            }
        } else if s.kind == asm::SHT_NOTE {
            SectionKind::Note
        } else if s.flags & asm::SHF_TLS != 0 {
            SectionKind::Tls
        } else if s.flags & asm::SHF_EXECINSTR != 0 {
            SectionKind::Text
        } else if s.flags & asm::SHF_WRITE != 0 {
            SectionKind::Data
        } else if s.flags & asm::SHF_ALLOC != 0 {
            SectionKind::ReadOnlyData
        } else {
            SectionKind::Other
        };
        let id = obj.add_section(Vec::new(), s.name.as_bytes().to_vec(), kind);
        obj.section_mut(id).flags = SectionFlags::Elf { sh_flags: s.flags };
        if s.kind == asm::SHT_NOBITS {
            obj.append_section_bss(id, s.size, s.align);
        } else {
            obj.set_section_data(id, s.data.clone(), s.align);
        }
        ids.push(id);
    }
    let mut symbol_ids: Vec<(String, SymbolId)> = Vec::new();
    for (name, info) in &o.symbols {
        // Ni les étiquettes `.L…`, ni les symboles seulement nommés par une
        // directive sans définition ni usage.
        if name.starts_with(".L")
            || (info.defined.is_none() && !info.referenced && !info.global && !info.weak)
        {
            continue;
        }
        let bind = if info.weak {
            STB_WEAK
        } else if info.global || info.defined.is_none() {
            STB_GLOBAL
        } else {
            STB_LOCAL
        };
        let section = match info.defined {
            Some((s, _)) => SymbolSection::Section(ids[s]),
            None => SymbolSection::Undefined,
        };
        // Un symbole d'une section des variables locales des fils est de
        // type `STT_TLS`, comme chez GNU as.
        let tls = info
            .defined
            .is_some_and(|(s, _)| o.sections[s].flags & asm::SHF_TLS != 0);
        let kind = if tls && info.kind == 0 {
            STT_TLS
        } else {
            info.kind
        };
        let id = obj.add_symbol(write::Symbol {
            name: name.as_bytes().to_vec(),
            value: info.value,
            size: info.size_value,
            kind: SymbolKind::Unknown,
            scope: if bind == STB_LOCAL {
                SymbolScope::Compilation
            } else {
                SymbolScope::Linkage
            },
            weak: info.weak,
            section,
            flags: SymbolFlags::Elf {
                st_info: (bind << 4) | kind,
                st_other: info.visibility,
            },
        });
        symbol_ids.push((name.clone(), id));
    }
    for (name, value) in &o.constants {
        if name.starts_with(".L") {
            continue;
        }
        obj.add_symbol(write::Symbol {
            name: name.as_bytes().to_vec(),
            value: *value as u64,
            size: 0,
            kind: SymbolKind::Unknown,
            scope: SymbolScope::Compilation,
            weak: false,
            section: SymbolSection::Absolute,
            flags: SymbolFlags::Elf {
                st_info: STB_LOCAL << 4,
                st_other: 0,
            },
        });
    }
    for (si, s) in o.sections.iter().enumerate() {
        for r in &s.relocs {
            let symbol = match &r.target {
                RelocTarget::Section(t) => obj.section_symbol(ids[*t]),
                RelocTarget::Symbol(n) => symbol_ids
                    .iter()
                    .find(|(name, _)| name == n)
                    .map(|(_, id)| *id)
                    .ok_or_else(|| format!("symbole `{n}` absent de la table"))?,
            };
            obj.add_relocation(
                ids[si],
                Relocation {
                    offset: r.offset,
                    symbol,
                    addend: r.addend,
                    flags: RelocationFlags::Elf { r_type: r.kind },
                },
            )
            .map_err(|e| e.to_string())?;
        }
    }
    obj.write().map_err(|e| e.to_string())
}
