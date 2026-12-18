//! `sbuild`, le pilote de construction de Silex : `cargo` dépend sans
//! option de `curl`, `libgit2` et `gix` ; `sbuild` lit ce que `cargo` lirait
//! (un plan fait sur l'hôte par `cargo metadata`, les `Cargo.toml`,
//! `.cargo/config.toml`) et lance `rustc` avec les mêmes arguments que
//! `cargo build -v`. Il reconstruit selon le contenu des sources, pas
//! selon leurs dates.
//!
//! Pris en charge (0.16.0) : bibliothèques d'un espace de travail et leurs
//! scripts de construction (`build.rs`, dépendances de construction,
//! bac à sable sous Silex), dépendances par chemin et copiées par
//! `cargo vendor`, fonctionnalités (résolveur 2, l'hôte à part), profils
//! `dev` et `release`, lints, `rustflags`, `--target`, `-j` borné par la
//! mémoire, un verrou par dossier de construction. Pas encore : macros
//! procédurales, exécutables. Le reste est refusé par un message.

pub mod cfg;
pub mod features;
pub mod manifest;
pub mod memory;
pub mod native;
pub mod plan;
pub mod run;
pub mod script;
pub mod units;
