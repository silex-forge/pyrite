//! L'assemblage : sections, symboles, directives, placement et valeurs
//! finales.
//!
//! 1. Les instructions déroulées ([`crate::source`]) remplissent les
//!    sections d'éléments : octets (instructions et données, avec leurs
//!    champs à remplir), sauts à placer, alignements, étiquettes.
//! 2. Le placement part de sauts courts et allonge ceux dont la cible est
//!    trop loin, jusqu'à ce que rien ne change (comme GNU as).
//! 3. Chaque champ prend sa valeur : une constante, ou une relocation pour
//!    l'éditeur de liens, selon les règles de GNU as (un saut vers un
//!    symbole de la même section est résolu, sauf symbole faible ou
//!    `@PLT` ; un appel vers un symbole global garde une relocation
//!    `R_X86_64_PLT32` ; une référence relative à `rip` vers un symbole
//!    global garde la sienne).

use std::collections::HashMap;

use iced_x86::Code;

use crate::expr::{self, Modifier, Resolver, Symbol, Value};
use crate::source::{self, Sink, Statement};
use crate::x86::{self, Encoded, Field};

/// Une section de sortie.
#[derive(Clone, Debug)]
pub struct Section {
    pub name: String,
    /// `SHF_*` d'ELF.
    pub flags: u64,
    /// `SHT_PROGBITS`, `SHT_NOBITS`…
    pub kind: u32,
    pub align: u64,
    items: Vec<Item>,
    /// Après placement : octets et relocations.
    pub data: Vec<u8>,
    pub size: u64,
    pub relocs: Vec<Reloc>,
}

#[derive(Clone, Debug)]
enum Item {
    Bytes {
        bytes: Vec<u8>,
        fields: Vec<Field>,
        insn: bool,
        line: usize,
    },
    Branch {
        short: Option<Code>,
        near: Code,
        target: Value,
        prefixes: Vec<String>,
        bits: u32,
        line: usize,
    },
    /// `.org` : remplit jusqu'au décalage `target` de la section.
    Org {
        target: Value,
        fill: u8,
        line: usize,
    },
    Align {
        align: u64,
        fill: Option<u8>,
        max: Option<u64>,
        after_data: bool,
    },
    Space {
        size: u64,
        fill: u8,
    },
}

/// Une relocation d'ELF.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reloc {
    pub offset: u64,
    pub kind: u32,
    pub target: RelocTarget,
    pub addend: i64,
}

/// Ce que vise une relocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelocTarget {
    /// Le symbole nommé.
    Symbol(String),
    /// Le symbole de la section (indice), pour une étiquette locale.
    Section(usize),
}

/// Un symbole nommé.
#[derive(Clone, Debug, Default)]
pub struct SymbolInfo {
    /// Section et élément qui le suit.
    pub defined: Option<(usize, usize)>,
    pub global: bool,
    pub weak: bool,
    /// `STV_*`.
    pub visibility: u8,
    /// `STT_*`.
    pub kind: u8,
    pub size: Option<Value>,
    /// Après placement.
    pub value: u64,
    pub size_value: u64,
    /// Nommé ailleurs que dans une définition (il faut l'écrire même
    /// indéfini).
    pub referenced: bool,
}

/// Le résultat de l'assemblage.
pub struct Object {
    pub sections: Vec<Section>,
    pub symbols: Vec<(String, SymbolInfo)>,
    /// Constantes nommées (`.set`, `=`), écrites comme GNU as en symboles
    /// locaux absolus, dans l'ordre de définition.
    pub constants: Vec<(String, i64)>,
}

pub const SHF_WRITE: u64 = 1;
pub const SHF_ALLOC: u64 = 2;
pub const SHF_EXECINSTR: u64 = 4;
pub const SHF_MERGE: u64 = 0x10;
pub const SHF_STRINGS: u64 = 0x20;
pub const SHF_TLS: u64 = 0x400;
pub const SHT_PROGBITS: u32 = 1;
pub const SHT_NOTE: u32 = 7;
pub const SHT_NOBITS: u32 = 8;
pub const STT_OBJECT: u8 = 1;
pub const STT_FUNC: u8 = 2;
pub const STV_INTERNAL: u8 = 1;
pub const STV_HIDDEN: u8 = 2;
pub const STV_PROTECTED: u8 = 3;

const R_X86_64_64: u32 = 1;
const R_X86_64_PC32: u32 = 2;
const R_X86_64_PLT32: u32 = 4;
const R_X86_64_32: u32 = 10;
const R_X86_64_32S: u32 = 11;
const R_X86_64_16: u32 = 12;
const R_X86_64_PC16: u32 = 13;
const R_X86_64_8: u32 = 14;
const R_X86_64_PC8: u32 = 15;
const R_X86_64_TPOFF32: u32 = 23;
const R_X86_64_PC64: u32 = 24;

/// L'assembleur.
pub struct Assembler {
    sections: Vec<Section>,
    current: usize,
    previous: usize,
    stack: Vec<(usize, usize)>,
    symbols: HashMap<String, SymbolInfo>,
    order: Vec<String>,
    consts: HashMap<String, i64>,
    const_order: Vec<String>,
    /// Emplacements sans nom (étiquettes numérotées, `.`) : section et
    /// élément qui suit.
    anonymous: Vec<Option<(usize, usize)>>,
    /// Étiquettes numérotées : (numéro, rang de définition) → emplacement.
    numeric: HashMap<(u32, usize), usize>,
    numeric_count: HashMap<u32, usize>,
    intel: bool,
    /// Le mode du processeur : 16, 32 ou 64 bits.
    bits: u32,
    /// Après placement : la forme longue de chaque saut.
    long: Vec<Vec<bool>>,
}

impl Default for Assembler {
    fn default() -> Self {
        let mut a = Assembler {
            sections: Vec::new(),
            current: 0,
            previous: 0,
            stack: Vec::new(),
            symbols: HashMap::new(),
            order: Vec::new(),
            consts: HashMap::new(),
            const_order: Vec::new(),
            anonymous: Vec::new(),
            numeric: HashMap::new(),
            numeric_count: HashMap::new(),
            intel: false,
            bits: 64,
            long: Vec::new(),
        };
        a.current = a.section(".text", None, None).unwrap_or(0);
        a
    }
}

/// Assemble un texte complet.
pub fn assemble(text: &str) -> Result<Object, String> {
    let mut a = Assembler::default();
    let statements = source::split(text);
    source::Expander::default().run(&statements, &mut a)?;
    a.finish()
}

/// Drapeaux et type par défaut d'une section d'après son nom.
fn default_attributes(name: &str) -> (u64, u32) {
    let starts = |p: &str| name == p || name.starts_with(&format!("{p}."));
    if starts(".text") {
        (SHF_ALLOC | SHF_EXECINSTR, SHT_PROGBITS)
    } else if starts(".bss") {
        (SHF_ALLOC | SHF_WRITE, SHT_NOBITS)
    } else if starts(".tbss") {
        (SHF_ALLOC | SHF_WRITE | SHF_TLS, SHT_NOBITS)
    } else if starts(".tdata") {
        (SHF_ALLOC | SHF_WRITE | SHF_TLS, SHT_PROGBITS)
    } else if starts(".data") {
        (SHF_ALLOC | SHF_WRITE, SHT_PROGBITS)
    } else if starts(".rodata") {
        (SHF_ALLOC, SHT_PROGBITS)
    } else if name.starts_with(".note") {
        (0, SHT_NOTE)
    } else {
        (0, SHT_PROGBITS)
    }
}

fn parse_flags(flags: &str) -> Result<u64, String> {
    let mut out = 0;
    for c in flags.chars() {
        out |= match c {
            'a' => SHF_ALLOC,
            'w' => SHF_WRITE,
            'x' => SHF_EXECINSTR,
            'M' => SHF_MERGE,
            'S' => SHF_STRINGS,
            'T' => SHF_TLS,
            _ => return Err(format!("drapeau de section `{c}` non pris en charge")),
        };
    }
    Ok(out)
}

fn parse_type(kind: &str) -> Result<u32, String> {
    match kind.trim_start_matches(['@', '%']) {
        "progbits" => Ok(SHT_PROGBITS),
        "nobits" => Ok(SHT_NOBITS),
        "note" => Ok(SHT_NOTE),
        other => Err(format!("type de section `{other}` non pris en charge")),
    }
}

fn unquote(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.starts_with('"') {
        expr::Parser::new(s).quoted()
    } else {
        Ok(s.to_string())
    }
}

/// Une chaîne de `.ascii` : échappements de GNU as.
fn string_literal(s: &str) -> Result<Vec<u8>, String> {
    let s = s.trim();
    let inner = s
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or_else(|| format!("chaîne attendue : `{s}`"))?;
    let mut out = Vec::new();
    let b = inner.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'\\' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = *b.get(i).ok_or("échappement tronqué")?;
        i += 1;
        match c {
            b'n' => out.push(b'\n'),
            b't' => out.push(b'\t'),
            b'r' => out.push(b'\r'),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'\\' | b'"' | b'\'' => out.push(c),
            b'x' => {
                let start = i;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let v =
                    u32::from_str_radix(&inner[start..i], 16).map_err(|_| "\\x sans chiffre")?;
                out.push(v as u8);
            }
            b'0'..=b'7' => {
                let start = i - 1;
                while i < b.len() && i < start + 3 && (b'0'..=b'7').contains(&b[i]) {
                    i += 1;
                }
                out.push(u32::from_str_radix(&inner[start..i], 8).unwrap_or(0) as u8);
            }
            _ => return Err(format!("échappement `\\{}` inconnu", c as char)),
        }
    }
    Ok(out)
}

impl Resolver for Assembler {
    fn symbol(&self, name: &str) -> Option<Value> {
        self.consts.get(name).map(|&v| Value::constant(v))
    }

    fn local(&self, n: u32, forward: bool) -> Result<Symbol, String> {
        let count = self.numeric_count.get(&n).copied().unwrap_or(0);
        if forward {
            // L'emplacement de la prochaine définition, réservé.
            Ok(Symbol::Anonymous(self.numeric_slot(n, count)))
        } else if count == 0 {
            Err(format!("étiquette `{n}b` sans définition avant"))
        } else {
            Ok(Symbol::Anonymous(self.numeric_slot(n, count - 1)))
        }
    }

    fn here(&self) -> Result<Symbol, String> {
        Ok(Symbol::Anonymous(self.here_slot()))
    }
}

impl Assembler {
    // Les emplacements sans nom se créent pendant l'évaluation, qui ne
    // prend qu'une référence partagée : ils sont réservés ici par un
    // compteur intérieur.
    fn numeric_slot(&self, n: u32, rank: usize) -> usize {
        if let Some(&id) = self.numeric.get(&(n, rank)) {
            return id;
        }
        let id = self.reserve(None);
        PENDING_NUMERIC.with(|p| p.borrow_mut().push(((n, rank), id)));
        id
    }

    fn here_slot(&self) -> usize {
        let at = (self.current, self.sections[self.current].items.len());
        self.reserve(Some(at))
    }

    fn reserve(&self, at: Option<(usize, usize)>) -> usize {
        PENDING_ANON.with(|p| {
            let mut p = p.borrow_mut();
            p.push(at);
            self.anonymous.len() + p.len() - 1
        })
    }

    /// Range les emplacements réservés pendant une évaluation.
    fn commit_reserved(&mut self) {
        PENDING_ANON.with(|p| self.anonymous.append(&mut p.borrow_mut()));
        PENDING_NUMERIC.with(|p| {
            for (key, id) in p.borrow_mut().drain(..) {
                self.numeric.insert(key, id);
            }
        });
    }

    fn eval(&mut self, text: &str) -> Result<Value, String> {
        let r = expr::parse(text).and_then(|e| e.eval(self));
        self.commit_reserved();
        r
    }

    /// La section `name`, créée au besoin.
    fn section(
        &mut self,
        name: &str,
        flags: Option<u64>,
        kind: Option<u32>,
    ) -> Result<usize, String> {
        if let Some(i) = self.sections.iter().position(|s| s.name == name) {
            return Ok(i);
        }
        let (dflags, dkind) = default_attributes(name);
        self.sections.push(Section {
            name: name.to_string(),
            flags: flags.unwrap_or(dflags),
            kind: kind.unwrap_or(dkind),
            align: 1,
            items: Vec::new(),
            data: Vec::new(),
            size: 0,
            relocs: Vec::new(),
        });
        Ok(self.sections.len() - 1)
    }

    fn switch(&mut self, to: usize) {
        if to != self.current {
            self.previous = self.current;
            self.current = to;
        }
    }

    fn info(&mut self, name: &str) -> &mut SymbolInfo {
        if !self.symbols.contains_key(name) {
            self.order.push(name.to_string());
        }
        self.symbols.entry(name.to_string()).or_default()
    }

    fn set_constant(&mut self, name: String, v: i64) {
        if !self.consts.contains_key(&name) {
            self.const_order.push(name.clone());
        }
        self.consts.insert(name, v);
    }

    fn define_label(&mut self, name: &str) -> Result<(), String> {
        let at = (self.current, self.sections[self.current].items.len());
        if let Ok(n) = name.parse::<u32>() {
            let rank = self.numeric_count.get(&n).copied().unwrap_or(0);
            match self.numeric.get(&(n, rank)) {
                Some(&id) => self.anonymous[id] = Some(at),
                None => {
                    self.anonymous.push(Some(at));
                    self.numeric.insert((n, rank), self.anonymous.len() - 1);
                }
            }
            self.numeric_count.insert(n, rank + 1);
            return Ok(());
        }
        if self.consts.contains_key(name) {
            return Err(format!("symbole `{name}` déjà défini"));
        }
        let info = self.info(name);
        if info.defined.is_some() {
            return Err(format!("symbole `{name}` déjà défini"));
        }
        info.defined = Some(at);
        Ok(())
    }

    fn push(&mut self, item: Item) {
        self.sections[self.current].items.push(item);
    }

    fn data(&mut self, size: usize, args: &str, line: usize) -> Result<(), String> {
        for arg in source::split_args(args) {
            let v = self.eval(&arg)?;
            self.note_references(&v);
            match v.as_constant() {
                Some(n) => {
                    check_range(n, size, false)?;
                    let bytes = n.to_le_bytes()[..size].to_vec();
                    self.push(Item::Bytes {
                        bytes,
                        fields: Vec::new(),
                        insn: false,
                        line,
                    });
                }
                None => {
                    let field = Field {
                        offset: 0,
                        size,
                        value: v,
                        pcrel: false,
                        signed: false,
                        branch: false,
                    };
                    self.push(Item::Bytes {
                        bytes: vec![0; size],
                        fields: vec![field],
                        insn: false,
                        line,
                    });
                }
            }
        }
        Ok(())
    }

    fn note_references(&mut self, v: &Value) {
        for (s, _) in &v.terms {
            if let Symbol::Named(n) = s {
                self.info(n).referenced = true;
            }
        }
    }

    fn after_data(&self) -> bool {
        matches!(
            self.sections[self.current]
                .items
                .iter()
                .rev()
                .find(|i| !matches!(i, Item::Align { .. })),
            Some(Item::Bytes { insn: false, .. } | Item::Space { .. })
        )
    }

    fn align(&mut self, bytes: u64, args: &[String]) -> Result<(), String> {
        if !bytes.is_power_of_two() {
            return Err(format!(
                "alignement {bytes} qui n'est pas une puissance de deux"
            ));
        }
        let fill = match args.get(1).filter(|a| !a.is_empty()) {
            Some(f) => Some(self.constant(f)? as u8),
            None => None,
        };
        let max = match args.get(2).filter(|a| !a.is_empty()) {
            Some(m) => Some(self.constant(m)? as u64),
            None => None,
        };
        let s = &mut self.sections[self.current];
        s.align = s.align.max(bytes);
        let after_data = self.after_data();
        self.push(Item::Align {
            align: bytes,
            fill,
            max,
            after_data,
        });
        Ok(())
    }

    fn directive(&mut self, word: &str, rest: &str, line: usize) -> Result<(), String> {
        let args = source::split_args(rest);
        let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
        match word {
            ".intel_syntax" => {
                if !rest.is_empty() && rest != "noprefix" {
                    return Err("seule `.intel_syntax noprefix` est prise en charge".into());
                }
                self.intel = true;
            }
            ".att_syntax" => self.intel = false,
            ".code16" => self.bits = 16,
            ".code32" => self.bits = 32,
            ".code64" => self.bits = 64,
            ".org" => {
                let target = self.eval(arg(0))?;
                let fill = if args.len() > 1 {
                    self.constant(arg(1))? as u8
                } else {
                    0
                };
                self.note_references(&target);
                self.push(Item::Org { target, fill, line });
            }
            ".text" | ".data" | ".bss" => {
                let s = self.section(word, None, None)?;
                self.switch(s);
            }
            ".section" | ".pushsection" => {
                let name = unquote(arg(0))?;
                if name.is_empty() {
                    return Err("section sans nom".into());
                }
                let flags = args
                    .get(1)
                    .map(|f| unquote(f).and_then(|f| parse_flags(&f)))
                    .transpose()?;
                let kind = args.get(2).map(|k| parse_type(k)).transpose()?;
                if args.len() > 3 {
                    return Err("groupes de sections non pris en charge".into());
                }
                let s = self.section(&name, flags, kind)?;
                if word == ".pushsection" {
                    self.stack.push((self.current, self.previous));
                    self.current = s;
                } else {
                    self.switch(s);
                }
            }
            ".popsection" => {
                let (c, p) = self
                    .stack
                    .pop()
                    .ok_or("`.popsection` sans `.pushsection`")?;
                self.current = c;
                self.previous = p;
            }
            ".previous" => std::mem::swap(&mut self.current, &mut self.previous),
            ".globl" | ".global" | ".weak" | ".local" | ".hidden" | ".protected" | ".internal" => {
                for name in &args {
                    let name = unquote(name)?;
                    let info = self.info(&name);
                    match word {
                        ".weak" => info.weak = true,
                        ".local" => info.global = false,
                        ".hidden" => info.visibility = STV_HIDDEN,
                        ".protected" => info.visibility = STV_PROTECTED,
                        ".internal" => info.visibility = STV_INTERNAL,
                        _ => info.global = true,
                    }
                }
            }
            ".type" => {
                let name = unquote(arg(0))?;
                let kind = match arg(1).trim_start_matches(['@', '%']) {
                    "function" => STT_FUNC,
                    "object" => STT_OBJECT,
                    "notype" => 0,
                    other => return Err(format!("type de symbole `{other}` non pris en charge")),
                };
                self.info(&name).kind = kind;
            }
            ".size" => {
                let name = unquote(arg(0))?;
                let v = self.eval(arg(1))?;
                self.info(&name).size = Some(v);
            }
            ".set" | ".equ" => {
                let name = unquote(arg(0))?;
                let v = self.constant(arg(1))?;
                self.set_constant(name, v);
            }
            ".p2align" => {
                let p = self.constant(arg(0))?;
                if !(0..=16).contains(&p) {
                    return Err(format!("`.p2align {p}` hors limites"));
                }
                self.align(1 << p, &args)?;
            }
            ".balign" | ".align" => {
                let b = self.constant(arg(0))?;
                self.align(u64::try_from(b).map_err(|_| "alignement négatif")?, &args)?;
            }
            ".byte" => self.data(1, rest, line)?,
            ".2byte" | ".short" | ".word" | ".value" => self.data(2, rest, line)?,
            ".4byte" | ".long" | ".int" => self.data(4, rest, line)?,
            ".8byte" | ".quad" => self.data(8, rest, line)?,
            ".ascii" | ".asciz" | ".string" => {
                for a in &args {
                    let mut bytes = string_literal(a)?;
                    if word != ".ascii" {
                        bytes.push(0);
                    }
                    self.push(Item::Bytes {
                        bytes,
                        fields: Vec::new(),
                        insn: false,
                        line,
                    });
                }
            }
            ".zero" | ".skip" | ".space" => {
                let size = self.constant(arg(0))?;
                let fill = if args.len() > 1 {
                    self.constant(arg(1))? as u8
                } else {
                    0
                };
                let size = u64::try_from(size).map_err(|_| "taille négative")?;
                self.push(Item::Space { size, fill });
            }
            _ => return Err(format!("directive `{word}` non prise en charge")),
        }
        Ok(())
    }

    /// Le placement : décalage de chaque élément de chaque section.
    fn layout(&mut self) -> Result<Vec<Vec<u64>>, String> {
        // `long[i][j]` : le saut j de la section i a sa forme longue.
        let mut long: Vec<Vec<bool>> = self
            .sections
            .iter()
            .map(|s| vec![false; s.items.len()])
            .collect();
        for (si, s) in self.sections.iter().enumerate() {
            for (ii, item) in s.items.iter().enumerate() {
                if let Item::Branch { short, target, .. } = item {
                    long[si][ii] = short.is_none() || self.branch_target(si, target).is_none();
                }
            }
        }
        // Chaque saut court est jugé sur le placement exact du moment
        // (sauts déjà allongés compris) ; un saut trop court s'allonge et
        // le placement est refait. Un alignement entre un saut et sa cible
        // peut absorber une croissance : juger sur un placement périmé
        // allongerait des sauts pour rien.
        loop {
            let mut changed = false;
            for (si, section_long) in long.iter_mut().enumerate() {
                for ii in 0..self.sections[si].items.len() {
                    let Item::Branch {
                        short: Some(short),
                        target,
                        prefixes,
                        bits,
                        ..
                    } = &self.sections[si].items[ii]
                    else {
                        continue;
                    };
                    if section_long[ii] {
                        continue;
                    }
                    let Some((at, addend)) = self.branch_target(si, target) else {
                        continue;
                    };
                    let starts = self.section_offsets(si, section_long)?;
                    let dest = starts[at].wrapping_add(addend as u64);
                    if x86::encode_branch(*short, prefixes, starts[ii], dest, *bits).is_none() {
                        section_long[ii] = true;
                        changed = true;
                    }
                }
            }
            if !changed {
                let starts = self.offsets(&long)?;
                self.long = long;
                return Ok(starts);
            }
        }
    }

    /// La cible d'un saut si elle se résout dans la section `si` :
    /// l'élément de l'étiquette et l'ajout.
    fn branch_target(&self, si: usize, target: &Value) -> Option<(usize, i64)> {
        if target.modifier == Some(Modifier::Plt) {
            return None;
        }
        let [(sym, 1)] = target.terms.as_slice() else {
            return None;
        };
        let at = match sym {
            Symbol::Named(n) => {
                let info = self.symbols.get(n)?;
                if info.weak {
                    return None;
                }
                info.defined?
            }
            Symbol::Anonymous(id) => (*self.anonymous.get(*id)?)?,
        };
        (at.0 == si).then_some((at.1, target.addend))
    }

    /// Les décalages des éléments, sauts selon `long`.
    fn offsets(&self, long: &[Vec<bool>]) -> Result<Vec<Vec<u64>>, String> {
        (0..self.sections.len())
            .map(|si| self.section_offsets(si, &long[si]))
            .collect()
    }

    /// Les décalages des éléments de la section `si` (et sa taille à la
    /// fin).
    fn section_offsets(&self, si: usize, long: &[bool]) -> Result<Vec<u64>, String> {
        {
            {
                let s = &self.sections[si];
                let mut at = 0u64;
                let mut starts = Vec::with_capacity(s.items.len() + 1);
                for (ii, item) in s.items.iter().enumerate() {
                    starts.push(at);
                    at += match item {
                        Item::Bytes { bytes, .. } => bytes.len() as u64,
                        Item::Space { size, .. } => *size,
                        Item::Branch {
                            short,
                            near,
                            prefixes,
                            bits,
                            ..
                        } => {
                            let code = if long[ii] {
                                *near
                            } else {
                                short.unwrap_or(*near)
                            };
                            x86::branch_len(code, prefixes, *bits) as u64
                        }
                        Item::Org { target, line, .. } => {
                            let to = self.org_target(si, target, &starts).ok_or_else(|| {
                                format!(
                                    "ligne {line} : `.org` attend une constante ou une étiquette \
                                     de la section, déjà placée"
                                )
                            })?;
                            to.checked_sub(at).ok_or_else(|| {
                                format!("ligne {line} : `.org` en arrière ({to} < {at})")
                            })?
                        }
                        Item::Align { align, max, .. } => {
                            let pad = at.next_multiple_of(*align) - at;
                            if max.is_some_and(|m| pad > m) { 0 } else { pad }
                        }
                    };
                }
                starts.push(at);
                Ok(starts)
            }
        }
    }

    /// Le décalage visé par `.org` : une constante, ou une étiquette déjà
    /// placée de la section `si` plus une constante.
    fn org_target(&self, si: usize, target: &Value, starts: &[u64]) -> Option<u64> {
        if target.modifier.is_some() {
            return None;
        }
        let base = match target.terms.as_slice() {
            [] => 0,
            [(sym, 1)] => {
                let at = match sym {
                    Symbol::Named(n) => self.symbols.get(n)?.defined?,
                    Symbol::Anonymous(id) => (*self.anonymous.get(*id)?)?,
                };
                if at.0 != si {
                    return None;
                }
                *starts.get(at.1)?
            }
            _ => return None,
        };
        base.checked_add_signed(target.addend)
    }

    fn finish(mut self) -> Result<Object, String> {
        if !self.stack.is_empty() {
            return Err("`.pushsection` sans `.popsection`".into());
        }
        for (id, at) in self.anonymous.iter().enumerate() {
            if at.is_none() {
                let n = self
                    .numeric
                    .iter()
                    .find(|(_, v)| **v == id)
                    .map(|((n, _), _)| *n);
                return Err(format!(
                    "étiquette `{}f` sans définition après",
                    n.unwrap_or(0)
                ));
            }
        }
        let starts = self.layout()?;
        let locate = |assembler: &Assembler, sym: &Symbol| -> Option<(usize, u64)> {
            let at = match sym {
                Symbol::Named(n) => assembler.symbols.get(n)?.defined?,
                Symbol::Anonymous(id) => (*assembler.anonymous.get(*id)?)?,
            };
            Some((at.0, starts[at.0][at.1]))
        };
        // Valeurs et tailles des symboles.
        for name in self.order.clone() {
            let info = &self.symbols[&name];
            let value = info.defined.map(|(s, i)| starts[s][i]);
            let size = match &info.size {
                Some(v) => {
                    let mut total = v.addend;
                    for (sym, sign) in &v.terms {
                        let (_, off) = locate(&self, sym)
                            .ok_or_else(|| format!("`.size {name}` : symbole inconnu"))?;
                        total += *sign * off as i64;
                    }
                    total as u64
                }
                None => 0,
            };
            let info = self.symbols.get_mut(&name).expect("symbole connu");
            info.value = value.unwrap_or(0);
            info.size_value = size;
        }
        // Octets et champs.
        let mut out_sections = Vec::new();
        for (si, s) in self.sections.iter().enumerate() {
            let mut data = Vec::new();
            let mut relocs = Vec::new();
            for (ii, item) in s.items.iter().enumerate() {
                let start = starts[si][ii];
                let end = starts[si][ii + 1];
                match item {
                    Item::Bytes {
                        bytes,
                        fields,
                        insn,
                        line,
                    } => {
                        let mut bytes = bytes.clone();
                        for f in fields {
                            let at = start + f.offset as u64;
                            let insn_end = if *insn && f.pcrel { Some(end) } else { None };
                            self.resolve(si, at, f, insn_end, &mut bytes, &mut relocs, &locate)
                                .map_err(|e| format!("ligne {line} : {e}"))?;
                        }
                        data.extend_from_slice(&bytes);
                    }
                    Item::Space { size, fill } => {
                        data.extend(std::iter::repeat_n(*fill, *size as usize))
                    }
                    Item::Org { fill, .. } => {
                        data.extend(std::iter::repeat_n(*fill, (end - start) as usize))
                    }
                    Item::Align {
                        fill, after_data, ..
                    } => {
                        let pad = (end - start) as usize;
                        if s.flags & SHF_EXECINSTR != 0 && fill.is_none() {
                            data.extend(nops(pad, *after_data));
                        } else {
                            data.extend(std::iter::repeat_n(fill.unwrap_or(0), pad));
                        }
                    }
                    Item::Branch {
                        short,
                        near,
                        target,
                        prefixes,
                        bits,
                        line,
                    } => {
                        let long = self.long[si][ii];
                        let code = if long { *near } else { short.unwrap_or(*near) };
                        // Un appel (sans forme courte) passe par les règles des
                        // champs : un symbole global garde sa relocation.
                        let local = if short.is_some() {
                            self.branch_target(si, target)
                        } else {
                            None
                        };
                        match local {
                            Some((at, addend)) => {
                                let dest = starts[si][at].wrapping_add(addend as u64);
                                let b = x86::encode_branch(code, prefixes, start, dest, *bits)
                                    .ok_or_else(|| format!("ligne {line} : cible trop loin"))?;
                                data.extend(b);
                            }
                            None => {
                                // Relocation : la cible est ailleurs.
                                let mut b =
                                    x86::encode_branch(code, prefixes, start, start + 2, *bits)
                                        .ok_or_else(|| format!("ligne {line} : saut impossible"))?;
                                if short.is_some() && !long {
                                    return Err(format!(
                                        "ligne {line} : saut court vers un symbole externe"
                                    ));
                                }
                                let len = b.len();
                                let f = Field {
                                    offset: len - 4,
                                    size: 4,
                                    value: target.clone(),
                                    pcrel: true,
                                    signed: true,
                                    branch: true,
                                };
                                self.resolve(
                                    si,
                                    start + (len - 4) as u64,
                                    &f,
                                    Some(end),
                                    &mut b,
                                    &mut relocs,
                                    &locate,
                                )
                                .map_err(|e| format!("ligne {line} : {e}"))?;
                                data.extend(b);
                            }
                        }
                    }
                }
            }
            let size = starts[si][s.items.len()];
            out_sections.push((data, size, relocs));
        }
        let mut sections = std::mem::take(&mut self.sections);
        for (s, (data, size, relocs)) in sections.iter_mut().zip(out_sections) {
            s.size = size;
            s.data = if s.kind == SHT_NOBITS {
                Vec::new()
            } else {
                data
            };
            s.relocs = relocs;
            s.items.clear();
        }
        let mut symbols = Vec::new();
        for name in &self.order {
            symbols.push((name.clone(), self.symbols[name].clone()));
        }
        let constants = self
            .const_order
            .iter()
            .map(|n| (n.clone(), self.consts[n]))
            .collect();
        Ok(Object {
            sections,
            symbols,
            constants,
        })
    }

    /// Donne sa valeur au champ `f` (à `at` dans la section `si`) : écrit
    /// dans `bytes` (décalage `f.offset`), ou ajoute une relocation.
    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &self,
        si: usize,
        at: u64,
        f: &Field,
        insn_end: Option<u64>,
        bytes: &mut [u8],
        relocs: &mut Vec<Reloc>,
        locate: &Locate<'_>,
    ) -> Result<(), String> {
        let mut constant = f.value.addend;
        let mut pos: Vec<&Symbol> = Vec::new();
        let mut neg: Vec<(usize, u64)> = Vec::new();
        for (sym, sign) in &f.value.terms {
            match sign {
                1 => pos.push(sym),
                -1 => neg.push(
                    locate(self, sym)
                        .ok_or_else(|| format!("`{sym}` soustrait mais pas défini"))?,
                ),
                _ => return Err("multiple d'un symbole non pris en charge".into()),
            }
        }
        // Relatif à la fin de l'instruction, s'il y a un symbole.
        if let Some(end) = insn_end
            && !pos.is_empty()
        {
            neg.push((si, end));
        }
        if pos.len() > 1 || neg.len() > 1 {
            return Err("expression trop complexe pour une relocation".into());
        }
        let global = |sym: &Symbol| match sym {
            Symbol::Named(n) => self.symbols.get(n).is_some_and(|i| i.global || i.weak),
            Symbol::Anonymous(_) => false,
        };
        let value: Option<i64> = match (pos.first(), neg.first()) {
            (None, None) => Some(constant),
            (None, Some(_)) => return Err("symbole soustrait seul".into()),
            (Some(p), Some(&(ns, noff))) => match locate(self, p) {
                Some((ps, poff)) if ps == ns && (!global(p) || ns != si) => {
                    Some(constant + poff as i64 - noff as i64)
                }
                _ if ns == si => {
                    // Relocation relative.
                    let pcrel_kind = match f.size {
                        8 => R_X86_64_PC64,
                        4 if f.branch && self.needs_plt(p, &f.value) => R_X86_64_PLT32,
                        4 => R_X86_64_PC32,
                        2 => R_X86_64_PC16,
                        _ => R_X86_64_PC8,
                    };
                    let (target, base) = self.reloc_target(p, locate)?;
                    constant += base as i64 + at as i64 - noff as i64;
                    relocs.push(Reloc {
                        offset: at,
                        kind: pcrel_kind,
                        target,
                        addend: constant,
                    });
                    None
                }
                _ => return Err("différence de symboles de sections différentes".into()),
            },
            (Some(p), None) => {
                let kind = match f.size {
                    4 if f.value.modifier == Some(Modifier::Tpoff) => R_X86_64_TPOFF32,
                    _ if f.value.modifier == Some(Modifier::Tpoff) => {
                        return Err("`@tpoff` hors d'un champ de 32 bits".into());
                    }
                    8 => R_X86_64_64,
                    4 if f.signed => R_X86_64_32S,
                    4 => R_X86_64_32,
                    2 => R_X86_64_16,
                    _ => R_X86_64_8,
                };
                let (target, base) = self.reloc_target(p, locate)?;
                relocs.push(Reloc {
                    offset: at,
                    kind,
                    target,
                    addend: constant + base as i64,
                });
                None
            }
        };
        // Une relocation : le champ reste nul (l'ajout est dans la
        // relocation).
        let v = value.unwrap_or(0);
        check_range(v, f.size, f.signed || f.pcrel)?;
        bytes[f.offset..f.offset + f.size].copy_from_slice(&v.to_le_bytes()[..f.size]);
        Ok(())
    }

    /// Un appel vers ce symbole passe par la table des procédures
    /// (`R_X86_64_PLT32`) : indéfini, faible, global, ou `@PLT`.
    fn needs_plt(&self, sym: &Symbol, v: &Value) -> bool {
        if v.modifier == Some(Modifier::Plt) {
            return true;
        }
        match sym {
            Symbol::Named(n) => self
                .symbols
                .get(n)
                .is_none_or(|i| i.defined.is_none() || i.weak || i.global),
            Symbol::Anonymous(_) => false,
        }
    }

    /// Le symbole d'une relocation : le symbole lui-même s'il est global
    /// ou indéfini, sinon celui de sa section (avec son décalage).
    fn reloc_target(
        &self,
        sym: &Symbol,
        locate: &Locate<'_>,
    ) -> Result<(RelocTarget, u64), String> {
        if let Symbol::Named(n) = sym {
            let info = self.symbols.get(n);
            if info.is_none_or(|i| i.global || i.weak || i.defined.is_none()) {
                return Ok((RelocTarget::Symbol(n.clone()), 0));
            }
        }
        let (s, off) = locate(self, sym).ok_or_else(|| format!("`{sym}` non défini"))?;
        Ok((RelocTarget::Section(s), off))
    }
}

/// Où est un symbole : section et décalage, après placement.
type Locate<'a> = dyn Fn(&Assembler, &Symbol) -> Option<(usize, u64)> + 'a;

thread_local! {
    static PENDING_ANON: std::cell::RefCell<Vec<Option<(usize, usize)>>> = const { std::cell::RefCell::new(Vec::new()) };
    static PENDING_NUMERIC: std::cell::RefCell<Vec<((u32, usize), usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Vérifie qu'une valeur tient dans `size` octets.
fn check_range(v: i64, size: usize, signed: bool) -> Result<(), String> {
    if size >= 8 {
        return Ok(());
    }
    let bits = size as u32 * 8;
    let smin = -(1i64 << (bits - 1));
    let smax = (1i64 << (bits - 1)) - 1;
    let umax = (1i64 << bits) - 1;
    let ok = if signed {
        v >= smin && v <= smax
    } else {
        v >= smin && v <= umax
    };
    if ok {
        Ok(())
    } else {
        Err(format!("valeur {v} hors d'un champ de {size} octets"))
    }
}

/// Les instructions sans effet de GNU as, de 1 à 11 octets.
const NOPS: [&[u8]; 11] = [
    &[0x90],
    &[0x66, 0x90],
    &[0x0f, 0x1f, 0x00],
    &[0x0f, 0x1f, 0x40, 0x00],
    &[0x0f, 0x1f, 0x44, 0x00, 0x00],
    &[0x66, 0x0f, 0x1f, 0x44, 0x00, 0x00],
    &[0x0f, 0x1f, 0x80, 0x00, 0x00, 0x00, 0x00],
    &[0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    &[0x66, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    &[0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    &[
        0x66, 0x66, 0x2e, 0x0f, 0x1f, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00,
    ],
];

/// Le bourrage d'alignement d'une section de code, comme GNU as : après
/// des données, d'abord un `nop` d'un octet ; au-delà de 87 octets, un
/// saut par-dessus ; puis le reste de la division par 11 en une
/// instruction, et des `nop` de 11 octets.
fn nops(mut pad: usize, after_data: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(pad);
    if pad == 0 {
        return out;
    }
    if after_data {
        out.push(0x90);
        pad -= 1;
    }
    if pad >= 88 {
        if pad - 2 <= 127 {
            out.extend([0xeb, (pad - 2) as u8]);
            pad -= 2;
        } else {
            out.push(0xe9);
            out.extend(((pad - 5) as u32).to_le_bytes());
            pad -= 5;
        }
    }
    if !pad.is_multiple_of(11) {
        out.extend_from_slice(NOPS[pad % 11 - 1]);
    }
    for _ in 0..pad / 11 {
        out.extend_from_slice(NOPS[10]);
    }
    out
}

impl Sink for Assembler {
    fn statement(&mut self, s: &Statement) -> Result<(), String> {
        self.statement_inner(s).map_err(|e| {
            if e.starts_with("ligne ") {
                e
            } else {
                format!("ligne {} : {e} (`{}`)", s.line, s.text)
            }
        })
    }

    fn constant(&mut self, text: &str) -> Result<i64, String> {
        let v = self.eval(text)?;
        v.as_constant()
            .ok_or_else(|| format!("`{text}` n'est pas une constante"))
    }

    fn defined(&self, name: &str) -> bool {
        self.consts.contains_key(name)
            || self.symbols.get(name).is_some_and(|i| i.defined.is_some())
    }
}

impl Assembler {
    fn statement_inner(&mut self, s: &Statement) -> Result<(), String> {
        let mut text = s.text.as_str();
        // Étiquettes en tête : `nom:`, `"nom":`, `1:`.
        loop {
            let t = text.trim_start();
            let (name, after) = if t.starts_with('"') {
                let mut p = expr::Parser::new(t);
                let name = p.quoted()?;
                let rest = p.rest();
                match rest.strip_prefix(':') {
                    Some(after) => (name, after),
                    None => break,
                }
            } else {
                let end = t
                    .find(|c: char| !(expr::is_symbol_char(c as u8)))
                    .unwrap_or(t.len());
                let after = &t[end..];
                if end == 0 || !after.starts_with(':') || after.starts_with("::") {
                    break;
                }
                (t[..end].to_string(), &after[1..])
            };
            self.define_label(&name)?;
            text = after;
        }
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        // `nom = expression`.
        if let Some((name, value)) = text.split_once('=')
            && !value.starts_with('=')
            && !name.trim().is_empty()
            && name.trim().bytes().all(expr::is_symbol_char)
        {
            let v = self.constant(value)?;
            self.set_constant(name.trim().to_string(), v);
            return Ok(());
        }
        let (word, rest) = source::head(text);
        if word.starts_with('.') {
            return self.directive(&word, rest, s.line);
        }
        if !self.intel {
            return Err(
                "syntaxe AT&T non prise en charge (`.intel_syntax noprefix` attendue)".into(),
            );
        }
        let mut parsed = x86::parse(text)?;
        parsed.bits = self.bits;
        let encoded = x86::encode(&parsed, self);
        self.commit_reserved();
        let item = match encoded? {
            Encoded::Fixed { bytes, fields } => {
                for f in &fields {
                    let v = f.value.clone();
                    self.note_references(&v);
                }
                Item::Bytes {
                    bytes,
                    fields,
                    insn: true,
                    line: s.line,
                }
            }
            Encoded::Branch {
                short,
                near,
                target,
                prefixes,
                bits,
            } => {
                self.note_references(&target);
                Item::Branch {
                    short,
                    near,
                    target,
                    prefixes,
                    bits,
                    line: s.line,
                }
            }
        };
        self.push(item);
        Ok(())
    }
}
