//! `rustc` de l'hôte avec Cranelift pour moteur : le pilote de l'étape 1
//! de la chaîne (`librustc_driver`) et le moteur Cranelift de l'étape 1,
//! le même code que le `rustc` de Silex. Il fait sur l'hôte les `.rlib`
//! que `rustc` refait sous Silex (`kernel-crate-on-silex`), à l'octet près.
//!
//! Le compilateur de l'étape 1 est lié statiquement : il ne peut pas
//! charger le moteur Cranelift en bibliothèque dynamique (qui apporterait
//! une seconde copie du pilote). Ce programme lie le moteur au pilote en
//! bibliothèque dynamique et le donne à `rustc_interface` par
//! `Config::make_codegen_backend`. Les options de session sont celles de
//! `rustc_driver::main` (`trimmed_def_paths`, suivie par le hachage).
//!
//! Construit par `scripts/chaine.sh --rustc` avec le `rustc` de l'étape 0,
//! celui qui a compilé l'étape 1.

#![feature(rustc_private)]

extern crate rustc_codegen_cranelift;
extern crate rustc_driver;
extern crate rustc_interface;

use std::process::ExitCode;

struct Cranelift;

impl rustc_driver::Callbacks for Cranelift {
    // Les options de session ne sont lisibles qu'ici, avant la session.
    #[allow(rustc::bad_opt_access)]
    fn config(&mut self, config: &mut rustc_interface::interface::Config) {
        // Comme `rustc_driver::main` (`TimePassesCallbacks`), que le `rustc`
        // de Silex appelle : l'option est suivie par le hachage de la crate.
        config.opts.trimmed_def_paths = true;
        config.make_codegen_backend = Some(Box::new(|_| {
            rustc_codegen_cranelift::__rustc_codegen_backend()
        }));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    rustc_driver::catch_with_exit_code(|| {
        rustc_driver::run_compiler(&args, &mut Cranelift);
    })
}
