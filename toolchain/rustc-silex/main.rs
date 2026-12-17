//! Programme d'entrée de `rustc` pour Silex.
//!
//! Silex n'a pas de bibliothèque dynamique : `rustc_driver` et le moteur
//! Cranelift y sont des `rlib`, liées ici en un seul exécutable statique.
//! Le moteur est inscrit auprès de `rustc_interface` (correctif
//! `toolchain/compilateur/0002`) avant de donner la main au pilote habituel.
//!
//! Construit par `scripts/chaine.sh --rustc`, avec le `rustc` de l'étage 1 de
//! la chaîne, contre les `rlib` du compilateur construit pour Silex.

#![feature(rustc_private)]

extern crate rustc_codegen_cranelift;
extern crate rustc_driver;
extern crate rustc_interface;

use std::process::ExitCode;

fn main() -> ExitCode {
    // Une seule inscription, avant toute compilation : `set` ne peut échouer.
    let _ = rustc_interface::util::STATIC_CODEGEN_BACKEND
        .set(("cranelift", rustc_codegen_cranelift::__rustc_codegen_backend));
    rustc_driver::main()
}
