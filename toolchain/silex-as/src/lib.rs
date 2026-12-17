//! `silex-as` : l'assembleur x86-64 de Silex.
//!
//! Il lit le texte que Cranelift (`rustc_codegen_cranelift`) écrit pour
//! `asm!` et `global_asm!` — syntaxe Intel de GNU as (`.intel_syntax
//! noprefix`), directives de sections, de symboles et de données, macros —
//! et écrit un objet ELF relogeable x86-64. L'encodage des instructions
//! vient de `iced-x86` ; l'analyse, le placement (sauts courts ou longs),
//! les relocations et l'objet ELF sont ici. Ce qu'il ne connaît pas est
//! refusé avec la ligne en cause, jamais assemblé au hasard.

pub mod asm;
pub mod elf;
pub mod expr;
pub mod source;
pub mod x86;

/// Assemble `text` en un objet ELF relogeable.
pub fn assemble(text: &str) -> Result<Vec<u8>, String> {
    elf::write(&asm::assemble(text)?)
}
