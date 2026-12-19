//! Instructions x86-64 en syntaxe Intel (`.intel_syntax noprefix`) : les
//! opérandes sont lus ici, l'encodage vient de `iced-x86`.
//!
//! Le choix de l'encodage suit GNU as : parmi les formes de `iced-x86` du
//! même mnémonique, valides en mode 64 bits, dont le nombre d'opérandes
//! convient et que l'encodeur accepte pour ces opérandes, la plus courte ;
//! à longueur égale, la première dans l'ordre de `iced-x86` (celui du
//! manuel d'Intel, que GNU as suit : `mov rax, rbx` donne `89 /r`). Un
//! immédiat ou un déplacement qui nomme un symbole prend la forme à 32
//! bits (sa valeur n'est connue qu'à la fin).

use std::collections::HashMap;
use std::sync::OnceLock;

use iced_x86::{Code, Encoder, Instruction, OpKind, Register, RepPrefixKind};

use crate::expr::{self, Expr, Resolver, Value};
use crate::source::split_args;

/// Un opérande lu.
#[derive(Clone, Debug, PartialEq)]
pub enum Operand {
    Reg(Register),
    Mem(Mem),
    /// `offset expr` : toujours un immédiat.
    Offset(Expr),
    /// Une expression nue : immédiat si elle est constante, cible pour un
    /// branchement, sinon un emplacement en mémoire (syntaxe Intel).
    Bare(Expr),
}

/// Un opérande en mémoire.
#[derive(Clone, Debug, PartialEq)]
pub struct Mem {
    /// Taille annoncée (`qword ptr`…), en octets.
    pub size: Option<usize>,
    pub segment: Register,
    pub base: Register,
    pub index: Register,
    pub scale: u32,
    pub disp: Option<Expr>,
}

/// Une instruction lue : préfixes, mnémonique, opérandes.
#[derive(Clone, Debug, PartialEq)]
pub struct Parsed {
    pub prefixes: Vec<String>,
    pub mnemonic: String,
    pub operands: Vec<Operand>,
    /// Le mode du processeur (`.code16`, `.code32`, `.code64`) : 16, 32
    /// ou 64.
    pub bits: u32,
}

/// Un champ d'une instruction encodée dont la valeur dépend d'un symbole :
/// rempli à la fin (constante) ou laissé à l'éditeur de liens
/// (relocation).
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// Décalage du champ dans l'instruction.
    pub offset: usize,
    /// Taille du champ en octets.
    pub size: usize,
    /// La valeur voulue.
    pub value: Value,
    /// Relatif à la fin de l'instruction (`rip`, branchement).
    pub pcrel: bool,
    /// Immédiat étendu par signe à 64 bits, ou déplacement absolu
    /// (relocation `R_X86_64_32S`).
    pub signed: bool,
    /// Un appel ou un saut (relocation `R_X86_64_PLT32` vers un symbole
    /// global).
    pub branch: bool,
}

/// Une instruction encodée.
#[derive(Clone, Debug, PartialEq)]
pub enum Encoded {
    /// Octets définitifs, et champs à remplir.
    Fixed { bytes: Vec<u8>, fields: Vec<Field> },
    /// Un saut vers une cible dont la distance n'est connue qu'au
    /// placement : forme courte (`rel8`) si elle existe et suffit, sinon
    /// la forme longue (`rel32`).
    Branch {
        short: Option<Code>,
        near: Code,
        target: Value,
        prefixes: Vec<String>,
        bits: u32,
    },
}

/// Registres par nom (minuscules).
fn registers() -> &'static HashMap<String, Register> {
    static MAP: OnceLock<HashMap<String, Register>> = OnceLock::new();
    MAP.get_or_init(|| {
        Register::values()
            .filter(|r| *r != Register::None)
            .map(|r| (format!("{r:?}").to_ascii_lowercase(), r))
            .collect()
    })
}

/// Le registre nommé `name`, s'il en est un.
pub fn register(name: &str) -> Option<Register> {
    registers().get(&name.to_ascii_lowercase()).copied()
}

/// Les formes de chaque mnémonique valides dans le mode `bits`.
fn forms(bits: u32) -> &'static HashMap<String, Vec<Code>> {
    static MAPS: [OnceLock<HashMap<String, Vec<Code>>>; 3] =
        [OnceLock::new(), OnceLock::new(), OnceLock::new()];
    let slot = match bits {
        16 => 0,
        32 => 1,
        _ => 2,
    };
    MAPS[slot].get_or_init(|| {
        let mut map: HashMap<String, Vec<Code>> = HashMap::new();
        for code in Code::values() {
            let info = code.op_code();
            let valid = match bits {
                16 => info.mode16(),
                32 => info.mode32(),
                _ => info.mode64(),
            };
            if !info.is_instruction() || !valid {
                continue;
            }
            let name = format!("{:?}", code.mnemonic()).to_ascii_lowercase();
            map.entry(name).or_default().push(code);
        }
        map
    })
}

/// Les noms de GNU as qui diffèrent de ceux de `iced-x86`.
fn alias(name: &str) -> &str {
    match name {
        "jz" => "je",
        "jnz" => "jne",
        "jc" | "jnae" => "jb",
        "jnc" | "jnb" => "jae",
        "jna" => "jbe",
        "jnbe" => "ja",
        "jnge" => "jl",
        "jnl" => "jge",
        "jng" => "jle",
        "jnle" => "jg",
        "jpe" => "jp",
        "jpo" => "jnp",
        "setz" => "sete",
        "setnz" => "setne",
        "setc" | "setnae" => "setb",
        "setnc" | "setnb" => "setae",
        "setna" => "setbe",
        "setnbe" => "seta",
        "setnge" => "setl",
        "setnl" => "setge",
        "setng" => "setle",
        "setnle" => "setg",
        "cmovz" => "cmove",
        "cmovnz" => "cmovne",
        "cmovc" | "cmovnae" => "cmovb",
        "cmovnc" | "cmovnb" => "cmovae",
        "cmovna" => "cmovbe",
        "cmovnbe" => "cmova",
        "cmovnge" => "cmovl",
        "cmovnl" => "cmovge",
        "cmovng" => "cmovle",
        "cmovnle" => "cmovg",
        "sal" => "shl",
        "retq" => "ret",
        "movabs" => "mov",
        other => other,
    }
}

/// Les formes d'un mnémonique de GNU as.
fn candidates(mnemonic: &str, bits: u32) -> Result<Vec<Code>, String> {
    // Formes que la taille seule distingue.
    let fixed = match mnemonic {
        "retfq" | "lretq" => Some(vec![Code::Retfq]),
        "iretq" => Some(vec![Code::Iretq]),
        "sysretq" => Some(vec![Code::Sysretq]),
        "sysexitq" => Some(vec![Code::Sysexitq]),
        _ => None,
    };
    if let Some(f) = fixed {
        return Ok(f);
    }
    let codes = forms(bits)
        .get(alias(mnemonic))
        .ok_or_else(|| format!("instruction `{mnemonic}` inconnue"))?;
    if mnemonic == "movabs" {
        // Seulement les formes à immédiat ou adresse de 64 bits.
        return Ok(codes
            .iter()
            .copied()
            .filter(|c| format!("{c:?}").contains("imm64") || format!("{c:?}").contains("moffs"))
            .collect());
    }
    Ok(codes.clone())
}

/// Tailles des mots `… ptr`.
fn size_keyword(word: &str) -> Option<usize> {
    Some(match word {
        "byte" => 1,
        "word" => 2,
        "dword" => 4,
        "fword" => 6,
        "qword" => 8,
        "tbyte" | "tword" => 10,
        "xmmword" | "oword" => 16,
        "ymmword" => 32,
        "zmmword" => 64,
        _ => return None,
    })
}

const PREFIXES: &[&str] = &["lock", "rep", "repe", "repz", "repne", "repnz"];

/// Lit une instruction (`[préfixes] mnémonique opérandes`).
pub fn parse(text: &str) -> Result<Parsed, String> {
    let mut rest = text.trim();
    let mut prefixes = Vec::new();
    let mnemonic = loop {
        let end = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
        let word = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim();
        if PREFIXES.contains(&word.as_str()) && !rest.is_empty() {
            prefixes.push(word);
            continue;
        }
        if PREFIXES.contains(&word.as_str()) {
            return Err(format!("préfixe `{word}` sans instruction"));
        }
        break word;
    };
    let operands = if rest.is_empty() {
        Vec::new()
    } else {
        split_args(rest)
            .iter()
            .map(|o| operand(o))
            .collect::<Result<_, _>>()?
    };
    Ok(Parsed {
        prefixes,
        mnemonic,
        operands,
        bits: 64,
    })
}

/// Lit un opérande.
fn operand(text: &str) -> Result<Operand, String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    if let Some(r) = register(&lower) {
        return Ok(Operand::Reg(r));
    }
    if let Some(rest) = lower.strip_prefix("offset ") {
        let rest = rest.trim_start().strip_prefix("flat:").unwrap_or(rest);
        let start = text.len() - rest.trim_start().len();
        return Ok(Operand::Offset(expr::parse(&text[start..])?));
    }
    // `<taille> ptr`, puis `segment:`, puis `[…]` ou une expression.
    let mut size = None;
    let mut body = text;
    let first = lower.split_whitespace().next().unwrap_or("");
    if let Some(s) = size_keyword(first) {
        size = Some(s);
        body = text[first.len()..].trim_start();
        let l = body.to_ascii_lowercase();
        if l.starts_with("ptr") && !l[3..].starts_with(|c: char| expr::is_symbol_char(c as u8)) {
            body = body[3..].trim_start();
        }
    }
    let mut segment = Register::None;
    if let Some((seg, after)) = body.split_once(':')
        && let Some(r) = register(seg.trim())
        && r.is_segment_register()
    {
        segment = r;
        body = after.trim_start();
    }
    if body.starts_with('[') || size.is_some() || segment != Register::None {
        return memory(body, size, segment).map(Operand::Mem);
    }
    Ok(Operand::Bare(expr::parse(text)?))
}

/// Lit `[base + index*scale + disp]` (ou `disp[…]`, ou une expression
/// seule quand la taille ou le segment annonce la mémoire).
fn memory(body: &str, size: Option<usize>, segment: Register) -> Result<Mem, String> {
    let mut mem = Mem {
        size,
        segment,
        base: Register::None,
        index: Register::None,
        scale: 1,
        disp: None,
    };
    let (outside, inside) = match body.find('[') {
        Some(open) => {
            let close = body.rfind(']').ok_or("`]` attendu")?;
            if close < open || !body[close + 1..].trim().is_empty() {
                return Err(format!("opérande en mémoire mal formé : `{body}`"));
            }
            (body[..open].trim(), &body[open + 1..close])
        }
        None => (body.trim(), ""),
    };
    let mut disp_terms: Vec<(bool, String)> = Vec::new();
    if !outside.is_empty() {
        disp_terms.push((false, outside.to_string()));
    }
    // Termes séparés par `+` ou `-` au premier niveau.
    let mut negative = false;
    let mut depth = 0;
    let mut current = String::new();
    let mut flush = |current: &mut String, negative: bool, mem: &mut Mem| -> Result<(), String> {
        let t = current.trim().to_string();
        current.clear();
        if t.is_empty() {
            return Ok(());
        }
        let lower = t.to_ascii_lowercase();
        if let Some(r) = register(&lower) {
            if negative {
                return Err(format!("registre soustrait : `{t}`"));
            }
            if mem.base == Register::None {
                mem.base = r;
            } else if mem.index == Register::None {
                mem.index = r;
            } else {
                return Err(format!("trop de registres dans `{body}`"));
            }
            return Ok(());
        }
        if let Some((a, b)) = lower.split_once('*') {
            let (reg, scale) = match (register(a.trim()), register(b.trim())) {
                (Some(r), None) => (r, b.trim()),
                (None, Some(r)) => (r, a.trim()),
                _ => {
                    disp_terms.push((negative, t));
                    return Ok(());
                }
            };
            if mem.index != Register::None || negative {
                return Err(format!("index en trop dans `{body}`"));
            }
            mem.index = reg;
            mem.scale = match scale {
                "1" => 1,
                "2" => 2,
                "4" => 4,
                "8" => 8,
                _ => return Err(format!("échelle `{scale}` invalide")),
            };
            return Ok(());
        }
        disp_terms.push((negative, t));
        Ok(())
    };
    for c in inside.chars() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth -= 1;
                current.push(c);
            }
            '+' | '-' if depth == 0 => {
                flush(&mut current, negative, &mut mem)?;
                negative = c == '-';
            }
            _ => current.push(c),
        }
    }
    flush(&mut current, negative, &mut mem)?;
    if !disp_terms.is_empty() {
        let mut text = String::new();
        for (i, (neg, t)) in disp_terms.iter().enumerate() {
            if *neg {
                text.push_str(" - ");
            } else if i > 0 {
                text.push_str(" + ");
            }
            text.push('(');
            text.push_str(t);
            text.push(')');
        }
        mem.disp = Some(expr::parse(&text)?);
    }
    Ok(mem)
}

/// Mnémoniques de branchement : une expression nue y est une cible.
pub fn is_branch(mnemonic: &str) -> bool {
    let m = alias(mnemonic);
    m == "jmp"
        || m == "call"
        || m == "loop"
        || m == "loope"
        || m == "loopne"
        || m == "jrcxz"
        || m == "jecxz"
        || (m.starts_with('j') && forms(64).contains_key(m))
}

/// Une instruction de chaîne sans opérande (`movsb`, `rep stosq`…).
fn string_instruction(p: &Parsed) -> Option<Result<Instruction, iced_x86::IcedError>> {
    if !p.operands.is_empty() {
        return None;
    }
    let rep = match p.prefixes.iter().map(String::as_str).find(|p| *p != "lock") {
        Some("rep" | "repe" | "repz") => RepPrefixKind::Repe,
        Some("repne" | "repnz") => RepPrefixKind::Repne,
        _ => RepPrefixKind::None,
    };
    let n = Register::None;
    Some(match p.mnemonic.as_str() {
        "movsb" => Instruction::with_movsb(64, n, rep),
        "movsw" => Instruction::with_movsw(64, n, rep),
        "movsd" => Instruction::with_movsd(64, n, rep),
        "movsq" => Instruction::with_movsq(64, n, rep),
        "stosb" => Instruction::with_stosb(64, rep),
        "stosw" => Instruction::with_stosw(64, rep),
        "stosd" => Instruction::with_stosd(64, rep),
        "stosq" => Instruction::with_stosq(64, rep),
        "lodsb" => Instruction::with_lodsb(64, n, rep),
        "lodsw" => Instruction::with_lodsw(64, n, rep),
        "lodsd" => Instruction::with_lodsd(64, n, rep),
        "lodsq" => Instruction::with_lodsq(64, n, rep),
        "scasb" => Instruction::with_scasb(64, rep),
        "scasw" => Instruction::with_scasw(64, rep),
        "scasd" => Instruction::with_scasd(64, rep),
        "scasq" => Instruction::with_scasq(64, rep),
        "cmpsb" => Instruction::with_cmpsb(64, n, rep),
        "cmpsw" => Instruction::with_cmpsw(64, n, rep),
        "cmpsd" => Instruction::with_cmpsd(64, n, rep),
        "cmpsq" => Instruction::with_cmpsq(64, n, rep),
        "insb" => Instruction::with_insb(64, rep),
        "insw" => Instruction::with_insw(64, rep),
        "insd" => Instruction::with_insd(64, rep),
        "outsb" => Instruction::with_outsb(64, n, rep),
        "outsw" => Instruction::with_outsw(64, n, rep),
        "outsd" => Instruction::with_outsd(64, n, rep),
        _ => return None,
    })
}

/// Un opérande évalué.
#[derive(Clone, Debug)]
enum Op {
    Reg(Register),
    Mem {
        mem: Mem,
        disp: Option<Value>,
        rip: bool,
    },
    /// Un immédiat ; `symbolic` s'il nomme un symbole (valeur à la fin).
    Imm {
        value: i64,
        symbolic: Option<Value>,
    },
    /// La cible d'un branchement.
    Target(Value),
}

/// Évalue les opérandes de `p`.
fn evaluate(p: &Parsed, r: &dyn Resolver) -> Result<Vec<Op>, String> {
    let branch = is_branch(&p.mnemonic);
    p.operands
        .iter()
        .map(|o| {
            Ok(match o {
                Operand::Reg(reg) => Op::Reg(*reg),
                Operand::Offset(e) => imm(e.eval(r)?),
                Operand::Bare(e) => {
                    let v = e.eval(r)?;
                    match v.as_constant() {
                        Some(_) => imm(v),
                        None if branch => Op::Target(v),
                        None => Op::Mem {
                            mem: Mem {
                                size: None,
                                segment: Register::None,
                                base: Register::None,
                                index: Register::None,
                                scale: 1,
                                disp: None,
                            },
                            disp: Some(v),
                            rip: false,
                        },
                    }
                }
                Operand::Mem(m) => {
                    let disp = m.disp.as_ref().map(|d| d.eval(r)).transpose()?;
                    Op::Mem {
                        mem: m.clone(),
                        disp,
                        rip: m.base == Register::RIP,
                    }
                }
            })
        })
        .collect()
}

fn imm(v: Value) -> Op {
    match v.as_constant() {
        Some(n) => Op::Imm {
            value: n,
            symbolic: None,
        },
        None => Op::Imm {
            value: 0,
            symbolic: Some(v),
        },
    }
}

/// La sorte d'immédiat que la forme `code` attend en opérande `n`, et
/// les valeurs qu'elle accepte.
fn immediate_kind(code: Code, n: u32, count: u32) -> Option<(OpKind, i128, i128)> {
    use iced_x86::OpCodeOperandKind as K;
    let info = code.op_code();
    let kind = info.op_kind(n);
    let prev_imm = n > 0 && n + 1 == count && matches!(info.op_kind(n - 1), K::imm8 | K::imm16);
    Some(match kind {
        K::imm8 if prev_imm => (OpKind::Immediate8_2nd, -0x80, 0xff),
        K::imm8 | K::imm4_m2z => (OpKind::Immediate8, -0x80, 0xff),
        K::imm8_const_1 => (OpKind::Immediate8, 1, 1),
        K::imm8sex16 => (OpKind::Immediate8to16, -0x80, 0x7f),
        K::imm8sex32 => (OpKind::Immediate8to32, -0x80, 0x7f),
        K::imm8sex64 => (OpKind::Immediate8to64, -0x80, 0x7f),
        K::imm16 => (OpKind::Immediate16, -0x8000, 0xffff),
        K::imm32 => (OpKind::Immediate32, -0x8000_0000, 0xffff_ffff),
        K::imm32sex64 => (OpKind::Immediate32to64, -0x8000_0000, 0x7fff_ffff),
        K::imm64 => (
            OpKind::Immediate64,
            i128::from(i64::MIN),
            i128::from(u64::MAX),
        ),
        _ => return None,
    })
}

/// La valeur d'un immédiat 8 bits étendu par signe, vue comme le ferait
/// GNU as : `0xfffffff0` convient à une opération sur 32 bits.
fn fits(kind: OpKind, value: i64, lo: i128, hi: i128) -> bool {
    let v = i128::from(value);
    if v >= lo && v <= hi {
        return true;
    }
    match kind {
        OpKind::Immediate8to32 => (0xffff_ff80..=0xffff_ffff).contains(&v),
        OpKind::Immediate8to16 => (0xff80..=0xffff).contains(&v),
        _ => false,
    }
}

/// Les sortes d'opérandes qu'aucun texte ne donne ici.
fn unsupported_kind(code: Code, n: u32, movabs: bool, bits: u32) -> bool {
    use iced_x86::OpCodeOperandKind as K;
    matches!(
        code.op_code().op_kind(n),
        K::br16_1
            | K::br32_1
            | K::br64_1
            | K::br16_2
            | K::br32_4
            | K::br64_4
            | K::xbegin_2
            | K::xbegin_4
            | K::brdisp_2
            | K::brdisp_4
            | K::farbr2_2
            | K::farbr4_2
            | K::seg_rSI
            | K::es_rDI
            | K::seg_rDI
            | K::seg_rBX_al
    ) || (code.op_code().op_kind(n) == K::mem_offs && !movabs && bits == 64)
}

/// Pose les opérandes sur une instruction de forme `code` ; `None` si la
/// forme ne convient pas.
fn assemble_form(code: Code, ops: &[Op], movabs: bool, bits: u32) -> Option<Instruction> {
    let mut i = Instruction::new();
    i.set_code(code);
    let count = i.op_count();
    if count as usize != ops.len() {
        return None;
    }
    for (n, op) in ops.iter().enumerate() {
        let n = n as u32;
        if unsupported_kind(code, n, movabs, bits) {
            return None;
        }
        let imm = immediate_kind(code, n, count);
        match (op, imm) {
            (Op::Reg(r), None) => {
                i.try_set_op_kind(n, OpKind::Register).ok()?;
                i.try_set_op_register(n, *r).ok()?;
            }
            (Op::Mem { mem, disp, rip }, None) => {
                i.try_set_op_kind(n, OpKind::Memory).ok()?;
                i.set_memory_base(mem.base);
                i.set_memory_index(mem.index);
                i.set_memory_index_scale(mem.scale);
                i.set_segment_prefix(mem.segment);
                // Hors du mode 64 bits, une adresse a la taille du mode
                // (GNU as : `mov eax, [0xd8]` en `.code16` donne
                // `66 a1 d8 00`).
                let wide = if bits == 64 { 8 } else { bits / 8 };
                let (value, size) = match disp.as_ref().map(|d| d.as_constant()) {
                    _ if *rip && bits != 64 => return None,
                    _ if *rip => (0, 8),
                    // Sans base : adresse absolue sur 32 bits étendus
                    // (taille 8 pour `iced-x86`, sans préfixe 0x67).
                    _ if mem.base == Register::None => (
                        disp.as_ref().and_then(Value::as_constant).unwrap_or(0),
                        wide,
                    ),
                    None | Some(Some(0)) => (0, 0),
                    Some(Some(v)) => (v, 1),
                    // Un symbole : 32 bits, rempli à la fin (taille 8 pour
                    // `iced-x86` : adressage sur 64 bits).
                    Some(None) => (0, wide),
                };
                let movabs_mem =
                    movabs && code.op_code().op_kind(n) == iced_x86::OpCodeOperandKind::mem_offs;
                i.set_memory_displ_size(if movabs_mem && bits == 64 { 8 } else { size });
                i.set_memory_displacement64(value as u64);
            }
            (Op::Imm { value, symbolic }, Some((kind, lo, hi))) => {
                if symbolic.is_some()
                    && !matches!(
                        kind,
                        OpKind::Immediate32 | OpKind::Immediate32to64 | OpKind::Immediate64
                    )
                {
                    return None;
                }
                if symbolic.is_none() && !fits(kind, *value, lo, hi) {
                    return None;
                }
                i.try_set_op_kind(n, kind).ok()?;
                let v = *value as u64;
                match kind {
                    OpKind::Immediate8
                    | OpKind::Immediate8to16
                    | OpKind::Immediate8to32
                    | OpKind::Immediate8to64 => i.set_immediate8(v as u8),
                    OpKind::Immediate8_2nd => i.set_immediate8_2nd(v as u8),
                    OpKind::Immediate16 => i.set_immediate16(v as u16),
                    OpKind::Immediate32 | OpKind::Immediate32to64 => i.set_immediate32(v as u32),
                    _ => i.set_immediate64(v),
                }
            }
            _ => return None,
        }
    }
    Some(i)
}

fn apply_prefixes(instr: &mut Instruction, prefixes: &[String]) {
    for p in prefixes {
        match p.as_str() {
            "lock" => instr.set_has_lock_prefix(true),
            "rep" | "repe" | "repz" => instr.set_has_repe_prefix(true),
            _ => instr.set_has_repne_prefix(true),
        }
    }
}

/// `mov` avec un registre de segment (et `ltr`, `lldt`…), comme GNU as : `mov ds, ax` prend
/// la forme à 32 bits (`8e d8`, sans préfixe), `mov rax, ds` aussi (sans
/// REX.W).
fn segment_moves(mnemonic: &str, mut ops: Vec<Op>) -> Vec<Op> {
    // De même pour les instructions système qui lisent 16 bits : `ltr ax`
    // donne `0f 00 d8`.
    if matches!(mnemonic, "ltr" | "lldt" | "verr" | "verw" | "lmsw")
        && let [Op::Reg(r)] = ops.as_slice()
        && r.is_gpr16()
    {
        return vec![Op::Reg(gpr32(*r, Register::AX))];
    }
    if mnemonic != "mov" || ops.len() != 2 {
        return ops;
    }
    let is_seg = |o: &Op| matches!(o, Op::Reg(r) if r.is_segment_register());
    match (&ops[0], &ops[1]) {
        (a, Op::Reg(r)) if is_seg(a) && r.is_gpr16() => ops[1] = Op::Reg(gpr32(*r, Register::AX)),
        (Op::Reg(r), b) if is_seg(b) && r.is_gpr64() => ops[0] = Op::Reg(gpr32(*r, Register::RAX)),
        _ => {}
    }
    ops
}

/// Le registre de 32 bits de même numéro que `r` (de la famille qui
/// commence à `first`).
fn gpr32(r: Register, first: Register) -> Register {
    let n = r as usize - first as usize;
    Register::values()
        .nth(Register::EAX as usize + n)
        .unwrap_or(r)
}

/// Encode `instr` (à l'adresse 0).
fn encode_one(
    instr: &Instruction,
    bits: u32,
) -> Result<(Vec<u8>, iced_x86::ConstantOffsets), String> {
    let mut e = Encoder::new(bits);
    e.encode(instr, 0).map_err(|err| err.to_string())?;
    let offsets = e.get_constant_offsets();
    Ok((e.take_buffer(), offsets))
}

/// Encode une instruction lue ; les symboles sont évalués par `r`.
pub fn encode(p: &Parsed, r: &dyn Resolver) -> Result<Encoded, String> {
    if p.prefixes.iter().any(|x| x != "lock") && p.prefixes.len() > 1 {
        return Err("préfixes de répétition en trop".into());
    }
    if let Some(i) = string_instruction(p) {
        let mut i = i.map_err(|e| e.to_string())?;
        if p.prefixes.iter().any(|x| x == "lock") {
            i.set_has_lock_prefix(true);
        }
        let (bytes, _) = encode_one(&i, p.bits)?;
        return Ok(Encoded::Fixed {
            bytes,
            fields: Vec::new(),
        });
    }
    let ops = evaluate(p, r)?;
    // Saut ou appel lointain direct (`ljmp 0x8, 0x7e00`), hors du mode
    // 64 bits où il n'existe pas.
    if let (
        "ljmp" | "lcall" | "jmp" | "call",
        [
            Op::Imm {
                value: sel,
                symbolic: None,
            },
            Op::Imm {
                value: off,
                symbolic: None,
            },
        ],
    ) = (p.mnemonic.as_str(), ops.as_slice())
        && p.bits != 64
    {
        let jump = matches!(p.mnemonic.as_str(), "ljmp" | "jmp");
        let code = match (jump, p.bits) {
            (true, 16) => Code::Jmp_ptr1616,
            (true, _) => Code::Jmp_ptr1632,
            (false, 16) => Code::Call_ptr1616,
            (false, _) => Code::Call_ptr1632,
        };
        let limit = if p.bits == 16 { 0xffff } else { 0xffff_ffff };
        let (Ok(sel), true) = (u16::try_from(*sel), (0..=limit).contains(off)) else {
            return Err(format!(
                "`{}` : sélecteur ou décalage trop grand",
                p.mnemonic
            ));
        };
        let i = Instruction::with_far_branch(code, sel, *off as u32).map_err(|e| e.to_string())?;
        let (bytes, _) = encode_one(&i, p.bits)?;
        return Ok(Encoded::Fixed {
            bytes,
            fields: Vec::new(),
        });
    }
    let codes = candidates(&p.mnemonic, p.bits)?;
    if let [Op::Target(target)] = ops.as_slice() {
        use iced_x86::OpCodeOperandKind as K;
        let with = |kind: K| {
            codes
                .iter()
                .copied()
                .find(|c| c.op_code().op_count() == 1 && c.op_code().op_kind(0) == kind)
        };
        let (short, near) = match p.bits {
            16 => (with(K::br16_1), with(K::br16_2)),
            32 => (with(K::br32_1), with(K::br32_4)),
            _ => (with(K::br64_1), with(K::br64_4)),
        };
        return match (short, near) {
            (None, None) => Err(format!("`{}` n'a pas de forme relative", p.mnemonic)),
            (short, Some(near)) => Ok(Encoded::Branch {
                short,
                near,
                target: target.clone(),
                prefixes: p.prefixes.clone(),
                bits: p.bits,
            }),
            (Some(_), None) => Err(format!(
                "`{}` vers une étiquette non pris en charge",
                p.mnemonic
            )),
        };
    }
    let movabs = p.mnemonic == "movabs";
    // En `.code16`, la forme à 16 bits est déjà la plus courte.
    let ops = if p.bits == 16 {
        ops
    } else {
        segment_moves(&p.mnemonic, ops)
    };
    // `xchg` et `test` sont commutatifs : GNU as prend aussi l'ordre
    // inverse s'il donne un encodage plus court (`xchg rax, rbx` : `48 93`).
    let mut orders = vec![ops.clone()];
    if matches!(p.mnemonic.as_str(), "xchg" | "test") && ops.len() == 2 {
        orders.push(vec![ops[1].clone(), ops[0].clone()]);
    }
    let mut best: Option<(Vec<u8>, iced_x86::ConstantOffsets, Instruction, Vec<Op>)> = None;
    let mut sizes = Vec::new();
    for ops in orders {
        // Une forme à 16 bits seulement si un opérande en a la taille (GNU
        // as pousse `push 0x80` sur 64 bits, pas `pushw`) ; en `.code16`,
        // de même pour les formes à 32 bits.
        let (rare, rare_size) = if p.bits == 16 { (32, 4) } else { (16, 2) };
        let sized = ops.iter().any(|o| match o {
            Op::Reg(r) => {
                if rare == 16 {
                    r.is_gpr16()
                } else {
                    r.is_gpr32()
                }
            }
            Op::Mem { mem, .. } => mem.size == Some(rare_size),
            _ => false,
        });
        for &code in &codes {
            if code.op_code().operand_size() == rare && !sized {
                continue;
            }
            let Some(mut instr) = assemble_form(code, &ops, movabs, p.bits) else {
                continue;
            };
            apply_prefixes(&mut instr, &p.prefixes);
            let Ok((bytes, offsets)) = encode_one(&instr, p.bits) else {
                continue;
            };
            let msize = instr.memory_size().size();
            let explicit = ops.iter().find_map(|o| match o {
                Op::Mem { mem, .. } => mem.size,
                _ => None,
            });
            if let Some(s) = explicit
                && msize != 0
                && msize != s
            {
                continue;
            }
            if msize != 0 && !sizes.contains(&msize) {
                sizes.push(msize);
            }
            // À longueur égale (`add ax, 1` en `.code16`), GNU as prend
            // l'immédiat de 8 bits étendu plutôt que la forme de
            // l'accumulateur.
            let imm8 = |i: &Instruction| {
                i.op_kinds()
                    .any(|k| matches!(k, OpKind::Immediate8to16 | OpKind::Immediate8to32))
            };
            if best.as_ref().is_none_or(|(b, _, bi, _)| {
                bytes.len() < b.len() || (bytes.len() == b.len() && imm8(&instr) && !imm8(bi))
            }) {
                best = Some((bytes, offsets, instr, ops.clone()));
            }
        }
    }
    let Some((bytes, offsets, instr, ops)) = best else {
        return Err(format!("opérandes invalides pour `{}`", p.mnemonic));
    };
    let has_mem = ops
        .iter()
        .any(|o| matches!(o, Op::Mem { mem, .. } if mem.size.is_none()));
    let has_reg = ops.iter().any(|o| matches!(o, Op::Reg(_)));
    if has_mem && !has_reg && sizes.len() > 1 {
        return Err(format!(
            "taille de l'opérande ambiguë pour `{}` (… ptr attendu)",
            p.mnemonic
        ));
    }
    let mut fields = Vec::new();
    for op in &ops {
        match op {
            Op::Mem { disp, rip, .. }
                if *rip || disp.as_ref().is_some_and(|d| d.as_constant().is_none()) =>
            {
                if !offsets.has_displacement() {
                    return Err("déplacement introuvable dans l'encodage".into());
                }
                fields.push(Field {
                    offset: offsets.displacement_offset(),
                    size: offsets.displacement_size(),
                    value: disp.clone().unwrap_or_else(|| Value::constant(0)),
                    pcrel: *rip,
                    signed: !*rip,
                    branch: false,
                });
            }
            Op::Imm {
                symbolic: Some(v), ..
            } => {
                fields.push(Field {
                    offset: offsets.immediate_offset(),
                    size: offsets.immediate_size(),
                    value: v.clone(),
                    pcrel: false,
                    signed: instr.op_kinds().any(|k| k == OpKind::Immediate32to64),
                    branch: false,
                });
            }
            _ => {}
        }
    }
    Ok(Encoded::Fixed { bytes, fields })
}

/// Encode un branchement de forme `code` vers `target` (décalage dans la
/// section) depuis `at` ; `None` si la cible est trop loin.
pub fn encode_branch(
    code: Code,
    prefixes: &[String],
    at: u64,
    target: u64,
    bits: u32,
) -> Option<Vec<u8>> {
    let mut i = Instruction::with_branch(code, target).ok()?;
    apply_prefixes(&mut i, prefixes);
    let mut e = Encoder::new(bits);
    e.encode(&i, at).ok()?;
    Some(e.take_buffer())
}

/// Longueur de la forme `code` d'un branchement.
pub fn branch_len(code: Code, prefixes: &[String], bits: u32) -> usize {
    // Une cible proche tient dans toutes les formes.
    encode_branch(code, prefixes, 0, 2, bits).map_or(0, |b| b.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::Symbol;

    struct NoSymbols;

    impl Resolver for NoSymbols {
        fn symbol(&self, _: &str) -> Option<Value> {
            None
        }
        fn local(&self, n: u32, _: bool) -> Result<Symbol, String> {
            Ok(Symbol::Anonymous(n as usize))
        }
        fn here(&self) -> Result<Symbol, String> {
            Ok(Symbol::Anonymous(0))
        }
    }

    fn bytes(text: &str) -> Vec<u8> {
        match encode(&parse(text).unwrap(), &NoSymbols).unwrap() {
            Encoded::Fixed { bytes, .. } => bytes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn encodages_de_gnu_as() {
        assert_eq!(bytes("mov rax, rbx"), [0x48, 0x89, 0xd8]);
        assert_eq!(bytes("mov rax, 5"), [0x48, 0xc7, 0xc0, 5, 0, 0, 0]);
        assert_eq!(bytes("mov eax, 5"), [0xb8, 5, 0, 0, 0]);
        assert_eq!(
            bytes("movabs rax, 0x123456789"),
            [0x48, 0xb8, 0x89, 0x67, 0x45, 0x23, 1, 0, 0, 0]
        );
        assert_eq!(bytes("add rax, 5"), [0x48, 0x83, 0xc0, 5]);
        assert_eq!(bytes("and eax, 0xfffffff0"), [0x83, 0xe0, 0xf0]);
        assert_eq!(bytes("xor eax, eax"), [0x31, 0xc0]);
        assert_eq!(bytes("mov qword ptr [rbx+0x8], rax"), [0x48, 0x89, 0x43, 8]);
        assert_eq!(bytes("rep movsb"), [0xf3, 0xa4]);
        assert_eq!(bytes("shl rax, 1"), [0x48, 0xd1, 0xe0]);
        assert_eq!(bytes("retfq"), [0x48, 0xcb]);
        assert_eq!(
            bytes("mov rax, qword ptr gs:[16]"),
            [0x65, 0x48, 0x8b, 0x04, 0x25, 16, 0, 0, 0]
        );
    }

    #[test]
    fn refus() {
        assert!(encode(&parse("mov rax, ebx").unwrap(), &NoSymbols).is_err());
        assert!(encode(&parse("inc [rax]").unwrap(), &NoSymbols).is_err());
        assert!(encode(&parse("frobnicate rax").unwrap(), &NoSymbols).is_err());
        assert!(encode(&parse("add al, 0x1ff").unwrap(), &NoSymbols).is_err());
        assert!(parse("rep").is_err());
    }
}
