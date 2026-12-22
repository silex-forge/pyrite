//! `cadres` : la place que chaque fonction réserve sur la pile dans son
//! prologue (`sub rsp, N`), pour comparer Cranelift et LLVM sur le même
//! code (conception, risque R9).

use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction, Mnemonic, OpKind, Register};
use object::{Object, ObjectSection, ObjectSymbol, SymbolKind};

use crate::symbols::readable;

/// Le cadre d'une fonction.
#[derive(Debug, Clone)]
pub struct Frame {
    pub symbol: String,
    pub address: u64,
    /// Octets dont le prologue descend `rsp` (`push`, `sub`, moins les
    /// `add` des sondes de pile).
    pub bytes: u64,
}

/// Le prologue s'arrête au premier saut, appel ou retour, ou après tant
/// d'instructions (les sondes d'un cadre de 64 Kio en déroulent 32).
const PROLOGUE: usize = 64;

/// Les cadres des fonctions de l'ELF qui en réservent un, du plus grand au
/// plus petit (puis par nom).
pub fn frames(elf: &[u8]) -> Result<Vec<Frame>, String> {
    let file = object::File::parse(elf).map_err(|e| format!("ELF illisible : {e}"))?;
    let mut out = Vec::new();
    for symbol in file
        .symbols()
        .filter(|s| s.kind() == SymbolKind::Text && s.is_definition())
    {
        let Some(index) = symbol.section_index() else {
            continue;
        };
        let section = file.section_by_index(index).map_err(|e| e.to_string())?;
        let data = section.data().map_err(|e| e.to_string())?;
        let start = symbol.address() - section.address();
        let Some(code) = data.get(start as usize..) else {
            continue;
        };
        let mut decoder = Decoder::with_ip(64, code, symbol.address(), DecoderOptions::NONE);
        let mut instruction = Instruction::default();
        // Descente nette de `rsp` ; un cadre n'est compté que si le
        // prologue a un `sub rsp` (les `push` seuls n'en font pas un).
        let (mut depth, mut reserved) = (0i64, false);
        for _ in 0..PROLOGUE {
            if !decoder.can_decode() {
                break;
            }
            decoder.decode_out(&mut instruction);
            if instruction.flow_control() != FlowControl::Next {
                break;
            }
            let on_rsp = instruction.op0_kind() == OpKind::Register
                && instruction.op0_register() == Register::RSP
                && instruction.op1_kind() != OpKind::Register;
            match instruction.mnemonic() {
                Mnemonic::Push => depth += 8,
                Mnemonic::Sub if on_rsp => {
                    depth += instruction.immediate(1) as i64;
                    reserved = true;
                }
                Mnemonic::Add if on_rsp => depth -= instruction.immediate(1) as i64,
                _ => {}
            }
        }
        if reserved && depth > 0 {
            let name = symbol.name().map(readable).unwrap_or_default();
            out.push(Frame {
                symbol: name,
                address: symbol.address(),
                bytes: depth as u64,
            });
        }
    }
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.symbol.cmp(&b.symbol)));
    Ok(out)
}
