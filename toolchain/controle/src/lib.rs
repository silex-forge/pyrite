//! Contrôles des binaires de Silex construits par Cranelift.
//!
//! - [`codegen`] : le noyau ne doit pas changer l'état étendu d'un fil
//!   (registres MMX, SSE, AVX, x87, `MXCSR`) ni accéder sous `rsp` (la
//!   cible n'a pas de zone rouge : une interruption l'écrase) ;
//! - [`diff`] : deux ELF qui devraient être identiques, comparés en-tête,
//!   segments, sections, symboles et relocations.

pub mod codegen;
pub mod diff;
pub mod frames;
mod symbols;
