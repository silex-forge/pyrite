//! `check-codegen` : ce que le code d'un noyau ne doit pas faire.
//!
//! La cible `x86_64-unknown-none` est à flottants logiciels, sans SSE ni
//! zone rouge ; Cranelift déclare pourtant toujours `sse` et `sse2`. Un
//! noyau qui **écrit** un registre MMX, SSE, AVX ou x87, ou `MXCSR`,
//! change l'état d'un fil utilisateur ; un accès **sous `rsp`** est écrasé
//! par la première interruption. Les deux sont refusés partout dans les
//! sections exécutables.
//!
//! Sont permis : la lecture de ces registres (l'autotest de Basalte lit
//! `xmm0` pour prouver que l'état d'un fil n'a pas fui vers un autre ; elle
//! ne change rien) et la sauvegarde ou la restauration de l'état entier
//! (`fxsave`, `xsave`, `xrstor`…), qui est le rôle du changement de fil.

use iced_x86::{
    CpuidFeature, Decoder, DecoderOptions, Formatter, GasFormatter, Instruction,
    InstructionInfoFactory, Mnemonic, OpAccess, OpKind, Register,
};
use object::{Object, ObjectSection, SectionKind};

use crate::symbols::Functions;

/// Ce qui est refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Écriture d'un registre MMX, SSE ou AVX (masques et tuiles compris),
    /// ou de `MXCSR`.
    SimdWrite,
    /// Instruction x87.
    X87,
    /// Accès à la mémoire sous `rsp`.
    BelowStack,
}

/// Une instruction refusée.
#[derive(Debug, Clone)]
pub struct Finding {
    pub address: u64,
    /// Fonction qui la contient (démêlée), et son décalage dans celle-ci.
    pub symbol: String,
    pub offset: u64,
    /// L'instruction, en syntaxe GNU as.
    pub instruction: String,
    pub kind: Kind,
}

/// Bilan d'un binaire.
#[derive(Debug, Default)]
pub struct Report {
    /// Instructions décodées.
    pub instructions: usize,
    /// Lectures permises de registres de l'état étendu.
    pub simd_reads: usize,
    /// Refusées.
    pub findings: Vec<Finding>,
    /// Dans une fonction de la liste permise : dites, pas refusées.
    pub allowed: Vec<Finding>,
}

/// Instructions qui changent l'état étendu sans le nommer en opérande.
const STATE_WRITERS: &[Mnemonic] = &[
    Mnemonic::Ldmxcsr,
    Mnemonic::Vldmxcsr,
    Mnemonic::Emms,
    Mnemonic::Femms,
    Mnemonic::Vzeroupper,
    Mnemonic::Vzeroall,
];

/// Sauvegarde et restauration de l'état entier : permises.
const STATE_SWITCH: &[CpuidFeature] = &[
    CpuidFeature::FXSR,
    CpuidFeature::XSAVE,
    CpuidFeature::XSAVEOPT,
    CpuidFeature::XSAVEC,
    CpuidFeature::XSAVES,
];

fn extended(register: Register) -> bool {
    register.is_xmm()
        || register.is_ymm()
        || register.is_zmm()
        || register.is_mm()
        || register.is_st()
        || register.is_k()
        || register.is_tmm()
}

fn writes(access: OpAccess) -> bool {
    matches!(
        access,
        OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
    )
}

/// Un accès mémoire explicite par `rsp` (ou `esp`) seul, avec un
/// déplacement négatif ; `lea` calcule une adresse sans y accéder, et un
/// index rend l'adresse inconnue (au-dessus de `rsp` dans le code vu).
fn below_stack(instruction: &Instruction) -> bool {
    instruction.mnemonic() != Mnemonic::Lea
        && (0..instruction.op_count()).any(|n| instruction.op_kind(n) == OpKind::Memory)
        && matches!(instruction.memory_base(), Register::RSP | Register::ESP)
        && instruction.memory_index() == Register::None
        && (instruction.memory_displacement64() as i64) < 0
}

/// Fin d'une table de sauts de Cranelift qui commence à `table` : des
/// décalages de 32 bits depuis la table, vers du code qui la suit ; la
/// table s'arrête au plus proche de ces codes.
fn jump_table_end(data: &[u8], base: u64, table: u64) -> u64 {
    let mut end = u64::MAX;
    let mut at = table;
    while at < end {
        let Some(bytes) = data.get((at - base) as usize..(at - base) as usize + 4) else {
            break;
        };
        let offset = i32::from_le_bytes(bytes.try_into().unwrap());
        if offset <= 0 {
            break;
        }
        end = end.min(table + offset as u64);
        at += 4;
    }
    at
}

/// Ce que l'instruction a de refusé, et si elle lit l'état étendu.
fn judge(instruction: &Instruction, info: &mut InstructionInfoFactory) -> (Option<Kind>, bool) {
    let features = instruction.cpuid_features();
    if features.contains(&CpuidFeature::FPU) {
        return (Some(Kind::X87), false);
    }
    if below_stack(instruction) {
        return (Some(Kind::BelowStack), false);
    }
    if features.iter().any(|f| STATE_SWITCH.contains(f)) {
        return (None, false);
    }
    if STATE_WRITERS.contains(&instruction.mnemonic()) {
        return (Some(Kind::SimdWrite), false);
    }
    let used = info.info(instruction).used_registers();
    let touched: Vec<_> = used.iter().filter(|u| extended(u.register())).collect();
    if touched.iter().any(|u| writes(u.access())) {
        return (Some(Kind::SimdWrite), false);
    }
    (None, !touched.is_empty())
}

/// Contrôle les sections exécutables de l'ELF `elf`.
pub fn check(elf: &[u8]) -> Result<Report, String> {
    check_with(elf, &[])
}

/// Comme [`check`], mais ce que contiennent les fonctions nommées dans
/// `allowed` (noms démêlés, sans empreinte) est dit à part, pas refusé :
/// l'`asm!` écrit à la main qui doit toucher l'état étendu.
pub fn check_with(elf: &[u8], allowed: &[String]) -> Result<Report, String> {
    let file = object::File::parse(elf).map_err(|e| format!("ELF illisible : {e}"))?;
    let functions = Functions::of(&file);
    let mut info = InstructionInfoFactory::new();
    let mut formatter = GasFormatter::new();
    let mut report = Report::default();
    for section in file.sections().filter(|s| s.kind() == SectionKind::Text) {
        let data = section
            .data()
            .map_err(|e| format!("section illisible : {e}"))?;
        let base = section.address();
        let end = base + data.len() as u64;
        let mut starts: Vec<u64> = functions
            .starts()
            .filter(|a| (base..end).contains(a))
            .collect();
        starts.dedup();
        // Deux passes : la première relève les octets que le code lit par
        // `[rip + d]` dans sa propre fonction (les constantes que Cranelift
        // place après le code : données, pas instructions) ; la seconde
        // juge les instructions en sautant ces octets.
        let mut constants: Vec<(u64, u64)> = Vec::new();
        for pass in 0..2 {
            let judging = pass == 1;
            let mut decoder = Decoder::with_ip(64, data, base, DecoderOptions::NONE);
            let mut instruction = Instruction::default();
            // Adresse que le dernier `lea r, [rip + d]` a calculée : la table
            // de sauts de Cranelift suit le `jmp r` qui s'en sert.
            let mut rip_lea = None;
            // Borne de l'index que Cranelift pose avant la table :
            // `mov r, N ; cmp … ; cmovb r, …` (N + 1 entrées).
            let mut mov_imm: Option<(Register, u64)> = None;
            let mut clamp = None;
            while decoder.can_decode() {
                let ip = decoder.ip();
                decoder.decode_out(&mut instruction);
                // Reprise au début d'une fonction que l'instruction décodée
                // chevauche (données ou remplissage entre deux fonctions).
                let next = starts.partition_point(|&s| s <= ip);
                if let Some(&start) = starts.get(next)
                    && start < instruction.next_ip()
                {
                    decoder
                        .set_position((start - base) as usize)
                        .map_err(|e| format!("reprise à {start:#x} : {e}"))?;
                    decoder.set_ip(start);
                    continue;
                }
                if judging
                    && let Some(&(_, after)) = constants
                        .iter()
                        .find(|&&(from, to)| from < instruction.next_ip() && ip < to)
                {
                    decoder
                        .set_position((after.min(end) - base) as usize)
                        .map_err(|e| format!("après la constante de {after:#x} : {e}"))?;
                    decoder.set_ip(after.min(end));
                    continue;
                }
                if instruction.is_invalid() {
                    continue;
                }
                if !judging {
                    let size = instruction.memory_size().size() as u64;
                    if instruction.is_ip_rel_memory_operand()
                        && instruction.mnemonic() != Mnemonic::Lea
                        && size > 0
                    {
                        let at = instruction.ip_rel_memory_address();
                        let same = |a: u64| starts.partition_point(|&s| s <= a);
                        if (base..end).contains(&at)
                            && same(at) == same(ip)
                            && at >= instruction.next_ip()
                        {
                            constants.push((at, at + size));
                        }
                    }
                }
                if instruction.mnemonic() == Mnemonic::Mov
                    && instruction.op0_kind() == OpKind::Register
                    && matches!(
                        instruction.op1_kind(),
                        OpKind::Immediate32 | OpKind::Immediate32to64
                    )
                {
                    mov_imm = Some((
                        instruction.op0_register().full_register(),
                        instruction.immediate(1),
                    ));
                } else if instruction.mnemonic() == Mnemonic::Cmovb
                    && let Some((register, n)) = mov_imm
                    && instruction.op0_register().full_register() == register
                {
                    clamp = Some(n);
                }
                if instruction.mnemonic() == Mnemonic::Lea && instruction.is_ip_rel_memory_operand()
                {
                    rip_lea = Some(instruction.ip_rel_memory_address());
                } else if instruction.mnemonic() == Mnemonic::Jmp
                    && instruction.op0_kind() == OpKind::Register
                    && rip_lea == Some(instruction.next_ip())
                {
                    let table = instruction.next_ip();
                    let after = match clamp.take() {
                        Some(n) => table + (n + 1) * 4,
                        None => jump_table_end(data, base, table),
                    }
                    .min(end);
                    decoder
                        .set_position((after - base) as usize)
                        .map_err(|e| format!("après la table de {table:#x} : {e}"))?;
                    decoder.set_ip(after);
                    rip_lea = None;
                }
                if !judging {
                    continue;
                }
                report.instructions += 1;
                let (kind, reads) = judge(&instruction, &mut info);
                if reads {
                    report.simd_reads += 1;
                }
                if let Some(kind) = kind {
                    let (symbol, offset) = functions.at(ip);
                    let mut text = String::new();
                    formatter.format(&instruction, &mut text);
                    let permitted = allowed
                        .iter()
                        .any(|a| symbol.strip_suffix(" (asm!)").unwrap_or(&symbol) == a);
                    let finding = Finding {
                        address: ip,
                        symbol,
                        offset,
                        instruction: text,
                        kind,
                    };
                    if permitted {
                        report.allowed.push(finding);
                    } else {
                        report.findings.push(finding);
                    }
                }
            }
        }
    }
    Ok(report)
}
