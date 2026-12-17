//! Espace de noms d'un processus : quel service de fichiers sert quel
//! chemin — logique pure, essayée sur l'hôte et sous Miri.
//!
//! - La **racine** `/` est le service de fichiers du processus (première
//!   capacité `endpoint:` de son manifeste, poignée nommée `fs`, ou entrée
//!   `/` de son espace de noms).
//! - Chaque **entrée** de l'espace de noms (bloc de lancement de version 2,
//!   Basalte 0.13.0) monte un autre service, ou une poignée bornée à un
//!   dossier d'un service (Ardoise : `derive`), sous un préfixe : `/toolchain`
//!   par exemple.
//! - [`Namespace::route`] normalise le chemin ([`resolve`] : `.`, `..`,
//!   `/` répétés), prend l'entrée au **préfixe le plus long**, composant
//!   par composant (`/toolchainx` n'est pas sous `/toolchain`), et rend le
//!   service et le chemin dans son sous-arbre. `..` se résout avant le
//!   choix du service : `/toolchain/..` est la racine, jamais un chemin qui
//!   sortirait du sous-arbre d'une entrée.
//! - Une entrée ne paraît pas dans la liste de son dossier parent.

use crate::fs::{FsError, PATH_MAX, ServicePath, resolve};

/// Entrées au plus (celles du bloc de lancement de Basalte).
pub const MAX_MOUNTS: usize = 32;

/// Une entrée : un préfixe normalisé (sans `/` de tête, jamais vide) et
/// le point d'appel du service qui le sert.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mount {
    prefix: ServicePath,
    endpoint: u64,
}

/// L'espace de noms : la racine et au plus [`MAX_MOUNTS`] entrées.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Namespace {
    /// Point d'appel de la racine ; 0 : aucun service.
    root: u64,
    mounts: [Option<Mount>; MAX_MOUNTS],
}

impl Namespace {
    /// Aucun service : tout chemin rend [`FsError::NoService`].
    pub const EMPTY: Self = Self {
        root: 0,
        mounts: [None; MAX_MOUNTS],
    };

    /// La racine servie par `endpoint` (0 : aucune), sans autre entrée.
    #[must_use]
    pub const fn with_root(endpoint: u64) -> Self {
        Self {
            root: endpoint,
            mounts: [None; MAX_MOUNTS],
        }
    }

    /// Le point d'appel de la racine (0 : aucun).
    #[must_use]
    pub const fn root(&self) -> u64 {
        self.root
    }

    /// Monte `endpoint` sous `prefix` (chemin absolu ; `/` remplace la
    /// racine). Un préfixe déjà monté change de service.
    ///
    /// # Errors
    ///
    /// [`FsError::InvalidInput`] pour un préfixe relatif, un point d'appel
    /// nul ou une table pleine ; celles de [`resolve`].
    pub fn mount(&mut self, prefix: &[u8], endpoint: u64) -> Result<(), FsError> {
        if prefix.first() != Some(&b'/') || endpoint == 0 {
            return Err(FsError::InvalidInput);
        }
        let prefix = resolve(prefix)?;
        if prefix.as_bytes().is_empty() {
            self.root = endpoint;
            return Ok(());
        }
        let same = |m: &Option<Mount>| m.is_some_and(|m| m.prefix == prefix);
        let slot = match self.mounts.iter().position(same) {
            Some(at) => at,
            None => self
                .mounts
                .iter()
                .position(Option::is_none)
                .ok_or(FsError::InvalidInput)?,
        };
        let mount = self.mounts.get_mut(slot).ok_or(FsError::InvalidInput)?;
        *mount = Some(Mount { prefix, endpoint });
        Ok(())
    }

    /// Le service de `path` et le chemin dans son sous-arbre.
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; [`FsError::NoService`] si personne ne sert
    /// ce chemin.
    pub fn route(&self, path: &[u8]) -> Result<(u64, ServicePath), FsError> {
        let full = resolve(path)?;
        let bytes = full.as_bytes();
        let mut best: Option<(&Mount, usize)> = None;
        for mount in self.mounts.iter().flatten() {
            let prefix = mount.prefix.as_bytes();
            let under =
                bytes.starts_with(prefix) && matches!(bytes.get(prefix.len()), None | Some(b'/'));
            if under && best.is_none_or(|(_, len)| prefix.len() > len) {
                best = Some((mount, prefix.len()));
            }
        }
        let Some((mount, len)) = best else {
            return match self.root {
                0 => Err(FsError::NoService),
                root => Ok((root, full)),
            };
        };
        let rest = bytes.get(len..).unwrap_or(&[]);
        Ok((mount.endpoint, resolve(rest)?))
    }

    /// Les entrées, préfixe écrit en chemin absolu (`/toolchain`) dans le
    /// tampon donné, pour les donner à un enfant.
    pub fn entries(&self) -> impl Iterator<Item = (Prefix, u64)> + '_ {
        self.mounts.iter().flatten().map(|m| {
            let mut out = Prefix {
                bytes: [0; PATH_MAX + 1],
                len: 0,
            };
            let inner = m.prefix.as_bytes();
            // Un préfixe tient en `PATH_MAX` octets, `/` compris en tête.
            let len = inner.len().saturating_add(1);
            if let Some(slot) = out.bytes.get_mut(1..len) {
                slot.copy_from_slice(inner);
                out.bytes[0] = b'/';
                out.len = len;
            }
            (out, m.endpoint)
        })
    }
}

/// Un préfixe absolu (`/a/b`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefix {
    bytes: [u8; PATH_MAX + 1],
    len: usize,
}

impl Prefix {
    /// Le préfixe, texte UTF-8 (les noms d'Ardoise le sont).
    #[must_use]
    pub fn as_str(&self) -> &str {
        let bytes = self.bytes.get(..self.len).unwrap_or(&[]);
        core::str::from_utf8(bytes).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routed(ns: &Namespace, path: &str) -> Result<(u64, String), FsError> {
        ns.route(path.as_bytes())
            .map(|(e, p)| (e, String::from_utf8(p.as_bytes().to_vec()).unwrap()))
    }

    #[test]
    fn empty_namespace_has_no_service() {
        assert_eq!(routed(&Namespace::EMPTY, "/a"), Err(FsError::NoService));
    }

    #[test]
    fn root_serves_everything_without_mounts() {
        let ns = Namespace::with_root(5);
        assert_eq!(routed(&ns, "/a/./b//c"), Ok((5, "a/b/c".into())));
        assert_eq!(routed(&ns, "/"), Ok((5, String::new())));
        assert_eq!(routed(&ns, "/.."), Err(FsError::NotFound));
    }

    #[test]
    fn longest_prefix_wins_by_whole_components() {
        let mut ns = Namespace::with_root(5);
        ns.mount(b"/toolchain", 7).unwrap();
        ns.mount(b"/toolchain/lib/rustlib", 9).unwrap();
        assert_eq!(routed(&ns, "/toolchain"), Ok((7, String::new())));
        assert_eq!(routed(&ns, "/toolchain/bin/x"), Ok((7, "bin/x".into())));
        assert_eq!(
            routed(&ns, "/toolchain/lib/rustlib/t/a.rlib"),
            Ok((9, "t/a.rlib".into()))
        );
        assert_eq!(routed(&ns, "/toolchainx/a"), Ok((5, "toolchainx/a".into())));
        assert_eq!(routed(&ns, "/tool"), Ok((5, "tool".into())));
    }

    #[test]
    fn dot_dot_is_resolved_before_choosing_the_service() {
        let mut ns = Namespace::with_root(5);
        ns.mount(b"/toolchain", 7).unwrap();
        assert_eq!(routed(&ns, "/toolchain/.."), Ok((5, String::new())));
        assert_eq!(
            routed(&ns, "/toolchain/../home/a"),
            Ok((5, "home/a".into()))
        );
        assert_eq!(routed(&ns, "/a/../toolchain/lib"), Ok((7, "lib".into())));
    }

    #[test]
    fn a_mount_without_root_serves_only_its_prefix() {
        let mut ns = Namespace::EMPTY;
        ns.mount(b"/toolchain", 7).unwrap();
        assert_eq!(routed(&ns, "/toolchain/lib"), Ok((7, "lib".into())));
        assert_eq!(routed(&ns, "/home"), Err(FsError::NoService));
    }

    #[test]
    fn mounting_slash_replaces_the_root_and_a_prefix_is_remounted() {
        let mut ns = Namespace::with_root(5);
        ns.mount(b"/", 6).unwrap();
        ns.mount(b"/t", 7).unwrap();
        ns.mount(b"/t/", 8).unwrap();
        assert_eq!(ns.root(), 6);
        assert_eq!(routed(&ns, "/t/a"), Ok((8, "a".into())));
        assert_eq!(ns.entries().count(), 1);
    }

    #[test]
    fn bad_mounts_are_refused() {
        let mut ns = Namespace::EMPTY;
        assert_eq!(ns.mount(b"t", 7), Err(FsError::InvalidInput));
        assert_eq!(ns.mount(b"/t", 0), Err(FsError::InvalidInput));
        assert_eq!(ns.mount(b"/..", 7), Err(FsError::NotFound));
        for i in 0..MAX_MOUNTS {
            ns.mount(format!("/m{i}").as_bytes(), 7).unwrap();
        }
        assert_eq!(ns.mount(b"/one-more", 7), Err(FsError::InvalidInput));
        assert_eq!(ns.mount(b"/m3", 8), Ok(()));
    }

    #[test]
    fn entries_are_absolute_prefixes() {
        let mut ns = Namespace::with_root(5);
        ns.mount(b"/toolchain/./lib", 7).unwrap();
        ns.mount(b"/data", 9).unwrap();
        let entries: Vec<(String, u64)> =
            ns.entries().map(|(p, e)| (p.as_str().into(), e)).collect();
        assert_eq!(entries, [("/toolchain/lib".into(), 7), ("/data".into(), 9)]);
    }
}
