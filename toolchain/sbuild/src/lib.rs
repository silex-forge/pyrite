//! `sbuild`, le pilote de construction de Silex : `cargo` dépend sans
//! option de `curl`, `libgit2` et `gix` ; `sbuild` lit ce que `cargo` lirait
//! (un plan fait sur l'hôte par `cargo metadata`, les `Cargo.toml`,
//! `.cargo/config.toml`) et lance `rustc` avec les mêmes arguments que
//! `cargo build -v`. Il reconstruit selon le contenu des sources, pas
//! selon leurs dates.
//!
//! Pris en charge (0.14.0) : bibliothèques d'un espace de travail, sans
//! `build.rs` ni macro procédurale, dépendances par chemin, fonctionnalités
//! (résolveur 2), profils `dev` et `release`, lints, `rustflags` de
//! `.cargo/config.toml`, `--target`. Le reste est refusé par un message.

pub mod features;
pub mod manifest;
pub mod plan;
pub mod run;
pub mod units;
