//! Ce que la bibliothèque standard de Rust prend à Silex.
//!
//! `std` pour la cible `x86_64-unknown-silex` ne parle au système que par
//! cette crate (conception de l'étape 4, 3) : ses fichiers
//! `library/std/src/sys/**/silex.rs` restent minces et appellent
//! `sys` (module de la cible seulement). C'est la crate publiable que recommande la question Q2.
//!
//! - [`line`](mod@line) : découpe de la sortie standard en lignes du journal du
//!   noyau (logique pure, essayée sur l'hôte et sous Miri) ;
//! - [`time`] : échéances du noyau, saturées (logique pure) ;
//! - [`tls`] : bloc des variables locales d'un fil, disposé comme le fait
//!   le chargeur de Basalte pour le fil initial (logique pure) ;
//! - [`threads`] : places des fils dans l'espace d'adresses, page de
//!   garde, et à qui est chaque place (logique pure) ;
//! - [`fs`] : chemins, erreurs et client du protocole de fichiers
//!   d'Ardoise, en lecture et en écriture (logique pure, essayée contre un
//!   faux service et contre le vrai serveur d'Ardoise) ;
//! - [`namespace`] : quel service sert quel chemin (préfixe le plus long,
//!   logique pure) ;
//! - `sys` (cible Silex seulement) : point de départ, journal, tas,
//!   sortie, aléa, horloges, sommeil, fils, attentes et transport des
//!   fichiers, chaque
//!   appel au noyau avec la capacité qu'il emploie.
//!
//! Aucune fonction n'y panique sur une réponse du noyau : une erreur est
//! rendue à `std` ou, faute d'appelant, mène à une sortie dite.
#![cfg_attr(not(test), no_std)]
// Variables locales des fils dans `sys` (comme `std` elle-même).
#![cfg_attr(target_os = "silex", feature(thread_local))]

pub mod fs;
pub mod line;
pub mod namespace;
pub mod ring;
pub mod threads;
pub mod time;
pub mod tls;

#[cfg(target_os = "silex")]
pub mod sys;
