//! Fichiers de `std` sur le service de fichiers d'Ardoise (protocole
//! `SFS1`, crate `ardoise-proto`), en lecture et en écriture — logique pure,
//! essayée sur l'hôte et sous Miri ; l'appel au noyau est le [`Link`]
//! donné par `sys` (cible Silex).
//!
//! - [`resolve`] : un chemin de `std` → un chemin du sous-arbre que le
//!   service donne au processus. La racine `/` de `std` est ce sous-arbre,
//!   le dossier courant aussi (pas de `set_current_dir`) ; `.` et les `/`
//!   répétés sont retirés, `..` remonte d'un nom, et au-delà de la racine
//!   c'est [`FsError::NotFound`] : aucun chemin ne sort du sous-arbre.
//! - [`Files`] : ouvrir (lire, écrire, créer, vider), lire, écrire, fixer
//!   la taille, métadonnées, lister, créer un dossier, renommer,
//!   supprimer, valider, fermer ; chaque refus du service devient une
//!   [`FsError`], une réponse hors protocole [`FsError::InvalidData`],
//!   jamais une panique. Ce que le service accorde décide : un sous-arbre
//!   en lecture seule refuse toute écriture (`PermissionDenied` ou
//!   `ReadOnlyFilesystem`).

use ardoise_proto::{Client, Error, Link, OpenFlags, Opened, Status, valid_name};
pub use ardoise_proto::{Handle, Kind, Metadata, NAME_MAX, PATH_MAX};

/// Pourquoi une opération de fichiers a échoué. Les noms suivent ceux de
/// `std::io::ErrorKind`, vers lesquels `std` les traduit un pour un.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    /// Le processus n'a pas de service de fichiers (aucune capacité
    /// `endpoint:` dans son manifeste) : `Unsupported`.
    NoService,
    /// Objet absent, ou chemin qui remonte au-delà de la racine.
    NotFound,
    /// Le nom existe déjà.
    AlreadyExists,
    /// Un dossier était attendu.
    NotADirectory,
    /// Un fichier était attendu.
    IsADirectory,
    /// Le dossier n'est pas vide.
    DirectoryNotEmpty,
    /// Nom invalide (vide, NUL, pas UTF-8, plus de 255 octets) ou chemin
    /// de plus de 255 octets.
    InvalidFilename,
    /// Demande refusée comme mal formée, ou impossible à écrire dans un
    /// message (décalage au-delà de 64 bits).
    InvalidInput,
    /// Le volume n'a plus la place.
    StorageFull,
    /// Le quota du domaine serait dépassé.
    QuotaExceeded,
    /// Le volume est en lecture seule.
    ReadOnlyFilesystem,
    /// Au-delà des limites du format.
    FileTooLarge,
    /// Le service refuse ce droit à ce processus.
    PermissionDenied,
    /// Volume abîmé à cet endroit, ou réponse du service hors protocole.
    InvalidData,
    /// Le volume porte ce que le service ne sait pas lire.
    Unsupported,
    /// Le reste : transport en échec (service mort), poignée inconnue,
    /// trop de poignées ouvertes, travail plafonné, périphérique en échec.
    Other,
}

impl FsError {
    /// L'erreur d'un refus du service.
    #[must_use]
    pub const fn from_status(status: Status) -> Self {
        match status {
            Status::NotFound => Self::NotFound,
            Status::Exists => Self::AlreadyExists,
            Status::NotADirectory => Self::NotADirectory,
            Status::NotAFile => Self::IsADirectory,
            Status::NotEmpty => Self::DirectoryNotEmpty,
            Status::InvalidName => Self::InvalidFilename,
            Status::BadRequest | Status::NotALink | Status::InvalidMove => Self::InvalidInput,
            Status::NoSpace => Self::StorageFull,
            Status::QuotaExceeded => Self::QuotaExceeded,
            Status::ReadOnly => Self::ReadOnlyFilesystem,
            Status::TooLarge => Self::FileTooLarge,
            Status::Denied => Self::PermissionDenied,
            Status::Corrupted => Self::InvalidData,
            Status::Unsupported => Self::Unsupported,
            Status::BadHandle | Status::TooManyHandles | Status::Io | Status::Limit => Self::Other,
        }
    }

    /// L'erreur d'un échec du client.
    #[must_use]
    pub const fn from_client<E>(error: &Error<E>) -> Self {
        match error {
            Error::Refused(status) => Self::from_status(*status),
            Error::Link(_) => Self::Other,
            Error::Malformed => Self::InvalidData,
            Error::Unsendable => Self::InvalidInput,
        }
    }

    /// Texte court, en anglais comme les messages de `std`.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::NoService => "no file service granted to this process",
            Self::NotFound => "not found",
            Self::AlreadyExists => "already exists",
            Self::NotADirectory => "not a directory",
            Self::IsADirectory => "is a directory",
            Self::DirectoryNotEmpty => "directory not empty",
            Self::InvalidFilename => "invalid file name or path too long",
            Self::InvalidInput => "request refused as malformed",
            Self::StorageFull => "volume full",
            Self::QuotaExceeded => "quota exceeded",
            Self::ReadOnlyFilesystem => "read-only volume",
            Self::FileTooLarge => "beyond the volume format",
            Self::PermissionDenied => "denied by the file service",
            Self::InvalidData => "damaged volume or malformed reply",
            Self::Unsupported => "volume feature not supported",
            Self::Other => "file service failure",
        }
    }
}

/// Un chemin du sous-arbre du service : au plus [`PATH_MAX`] octets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServicePath {
    bytes: [u8; PATH_MAX],
    len: usize,
}

impl ServicePath {
    /// Les octets du chemin (vide : la racine).
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&[])
    }
}

/// Le chemin du service pour le chemin `path` de `std` (voir le module).
///
/// # Errors
///
/// [`FsError::NotFound`] si `..` remonte au-delà de la racine,
/// [`FsError::InvalidFilename`] pour un nom invalide ou un chemin de plus
/// de [`PATH_MAX`] octets (même s'il redescendait ensuite).
pub fn resolve(path: &[u8]) -> Result<ServicePath, FsError> {
    let mut out = ServicePath {
        bytes: [0; PATH_MAX],
        len: 0,
    };
    for name in path.split(|&b| b == b'/') {
        match name {
            b"" | b"." => {}
            b".." => {
                if out.len == 0 {
                    return Err(FsError::NotFound);
                }
                let kept = out.as_bytes().iter().rposition(|&b| b == b'/');
                out.len = kept.unwrap_or(0);
            }
            _ => {
                if !valid_name(name) {
                    return Err(FsError::InvalidFilename);
                }
                let sep = usize::from(out.len != 0);
                let end = out
                    .len
                    .checked_add(sep)
                    .and_then(|at| at.checked_add(name.len()))
                    .filter(|&end| end <= PATH_MAX)
                    .ok_or(FsError::InvalidFilename)?;
                if sep == 1 {
                    *out.bytes.get_mut(out.len).ok_or(FsError::InvalidFilename)? = b'/';
                }
                let start = out.len.saturating_add(sep);
                out.bytes
                    .get_mut(start..end)
                    .ok_or(FsError::InvalidFilename)?
                    .copy_from_slice(name);
                out.len = end;
            }
        }
    }
    Ok(out)
}

/// Une entrée de dossier : son nom est dans le tampon donné à
/// [`Files::next_entry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirEntry {
    /// Longueur du nom, 1 à [`NAME_MAX`].
    pub len: usize,
    /// Métadonnées.
    pub meta: Metadata,
}

/// Comment ouvrir un fichier (les options de `std::fs::OpenOptions`, sauf
/// `append`, qui ne change que la position d'écriture, tenue par `std`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// Lire.
    pub read: bool,
    /// Écrire.
    pub write: bool,
    /// Créer le fichier s'il manque (avec `write`).
    pub create: bool,
    /// Créer le fichier, refusé s'il existe (avec `write`).
    pub create_new: bool,
    /// Vider le fichier à l'ouverture (avec `write`).
    pub truncate: bool,
}

impl Access {
    /// Les drapeaux du protocole ; `None` pour une combinaison que `std`
    /// refuse (ni lire ni écrire ; créer ou vider sans écrire).
    #[must_use]
    pub const fn flags(self) -> Option<OpenFlags> {
        if !self.read && !self.write {
            return None;
        }
        if !self.write {
            return if self.create || self.create_new || self.truncate {
                None
            } else {
                Some(OpenFlags::READ)
            };
        }
        let mut flags = OpenFlags::WRITE;
        if self.create || self.create_new {
            flags = flags.union(OpenFlags::CREATE);
        }
        if self.create_new {
            flags = flags.union(OpenFlags::EXCLUSIVE);
        }
        if self.truncate {
            flags = flags.union(OpenFlags::TRUNCATE);
        }
        Some(flags)
    }
}

/// Les fichiers d'un processus, sur le transport `L`.
#[derive(Debug)]
pub struct Files<L> {
    client: Client<L>,
}

impl<L: Link> Files<L> {
    /// Fichiers au-dessus de `link`.
    pub const fn new(link: L) -> Self {
        Self {
            client: Client::new(link),
        }
    }

    /// Ouvre en lecture le fichier `path` (chemin de `std`).
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; [`FsError::IsADirectory`] pour un dossier ;
    /// les refus du service.
    pub fn open_file(&mut self, path: &[u8]) -> Result<(Handle, u64), FsError> {
        self.open_with(path, OpenFlags::READ)
    }

    /// Ouvre le dossier `path` (chemin de `std`) pour le lister.
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; [`FsError::NotADirectory`] pour un fichier ;
    /// les refus du service.
    pub fn open_dir(&mut self, path: &[u8]) -> Result<Handle, FsError> {
        self.open_with(path, OpenFlags::DIRECTORY)
            .map(|(dir, _)| dir)
    }

    /// Ouvre le fichier `path` (chemin de `std`) comme le dit `access` ;
    /// rend la poignée et la taille (après un éventuel vidage).
    ///
    /// # Errors
    ///
    /// [`FsError::InvalidInput`] pour une combinaison refusée (voir
    /// [`Access::flags`]) ; celles de [`resolve`] ; les refus du service.
    pub fn open(&mut self, path: &[u8], access: Access) -> Result<(Handle, u64), FsError> {
        let flags = access.flags().ok_or(FsError::InvalidInput)?;
        self.open_with(path, flags)
    }

    fn open_with(&mut self, path: &[u8], flags: OpenFlags) -> Result<(Handle, u64), FsError> {
        let path = resolve(path)?;
        self.client
            .open(path.as_bytes(), flags)
            .map(|Opened { handle, size, .. }| (handle, size))
            .map_err(|e| FsError::from_client(&e))
    }

    /// Lit le fichier `file` à `offset` dans `buf` ; rend le nombre
    /// d'octets lus, moindre que `buf.len()` à la fin du fichier seulement.
    ///
    /// # Errors
    ///
    /// Les refus du service ; [`FsError::InvalidData`] pour une réponse
    /// plus longue que demandé.
    pub fn read(&mut self, file: Handle, offset: u64, buf: &mut [u8]) -> Result<usize, FsError> {
        self.client
            .read(file, offset, buf)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Écrit tout `data` dans le fichier `file` à `offset` (plusieurs
    /// messages au besoin). Un refus en route laisse écrit ce qui précède.
    ///
    /// # Errors
    ///
    /// Les refus du service ([`FsError::StorageFull`],
    /// [`FsError::PermissionDenied`]…) ; [`FsError::InvalidInput`] au-delà
    /// de 64 bits.
    pub fn write(&mut self, file: Handle, offset: u64, data: &[u8]) -> Result<(), FsError> {
        self.client
            .write(file, offset, data)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Fixe la taille du fichier `file` (le prolongement se lit en zéros).
    ///
    /// # Errors
    ///
    /// Les refus du service.
    pub fn set_len(&mut self, file: Handle, size: u64) -> Result<(), FsError> {
        self.client
            .truncate(file, size)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Crée le dossier `path` (chemin de `std`) ; son parent doit exister.
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; [`FsError::AlreadyExists`],
    /// [`FsError::NotFound`] (parent absent)…
    pub fn make_dir(&mut self, path: &[u8]) -> Result<(), FsError> {
        let path = Self::named(path)?;
        self.client
            .make_dir(path.as_bytes())
            .map_err(|e| FsError::from_client(&e))
    }

    /// Renomme ou déplace `from` vers `to` (chemins de `std`) ; une cible
    /// de même genre est remplacée, comme `std::fs::rename` l'attend.
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; les refus du service.
    pub fn rename(&mut self, from: &[u8], to: &[u8]) -> Result<(), FsError> {
        let from = Self::named(from)?;
        let to = Self::named(to)?;
        self.client
            .rename(from.as_bytes(), to.as_bytes(), true)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Supprime le fichier (ou le lien) `path`.
    ///
    /// # Errors
    ///
    /// [`FsError::IsADirectory`] pour un dossier ; celles de [`resolve`] ;
    /// les refus du service.
    pub fn remove_file(&mut self, path: &[u8]) -> Result<(), FsError> {
        let path = Self::named(path)?;
        if self.kind(&path)? == Kind::Directory {
            return Err(FsError::IsADirectory);
        }
        self.remove(&path)
    }

    /// Supprime le dossier vide `path`.
    ///
    /// # Errors
    ///
    /// [`FsError::NotADirectory`] pour autre chose qu'un dossier,
    /// [`FsError::DirectoryNotEmpty`] ; celles de [`resolve`] ; les refus du
    /// service.
    pub fn remove_dir(&mut self, path: &[u8]) -> Result<(), FsError> {
        let path = Self::named(path)?;
        if self.kind(&path)? != Kind::Directory {
            return Err(FsError::NotADirectory);
        }
        self.remove(&path)
    }

    /// Valide tout ce qui précède sur le volume (rend durable un volume
    /// qui l'est).
    ///
    /// # Errors
    ///
    /// Les refus du service.
    pub fn sync(&mut self) -> Result<(), FsError> {
        self.client
            .sync()
            .map(|_| ())
            .map_err(|e| FsError::from_client(&e))
    }

    /// Le chemin du service d'un objet nommé : jamais la racine du
    /// sous-arbre, qu'aucune opération sur un nom ne touche.
    fn named(path: &[u8]) -> Result<ServicePath, FsError> {
        let path = resolve(path)?;
        if path.as_bytes().is_empty() {
            return Err(FsError::InvalidInput);
        }
        Ok(path)
    }

    fn kind(&mut self, path: &ServicePath) -> Result<Kind, FsError> {
        self.client
            .stat_path(path.as_bytes())
            .map(|meta| meta.kind)
            .map_err(|e| FsError::from_client(&e))
    }

    fn remove(&mut self, path: &ServicePath) -> Result<(), FsError> {
        self.client
            .remove(path.as_bytes())
            .map_err(|e| FsError::from_client(&e))
    }

    /// Métadonnées de l'objet ouvert `handle`.
    ///
    /// # Errors
    ///
    /// Les refus du service.
    pub fn stat(&mut self, handle: Handle) -> Result<Metadata, FsError> {
        self.client
            .stat(handle)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Métadonnées de l'objet `path` (chemin de `std`).
    ///
    /// # Errors
    ///
    /// Celles de [`resolve`] ; les refus du service.
    pub fn stat_path(&mut self, path: &[u8]) -> Result<Metadata, FsError> {
        let path = resolve(path)?;
        self.client
            .stat_path(path.as_bytes())
            .map_err(|e| FsError::from_client(&e))
    }

    /// L'entrée du dossier `dir` qui suit `after` (vide : la première),
    /// son nom écrit dans `name` ; `None` après la dernière. Les noms
    /// croissent strictement : un parcours finit, quoi que réponde le
    /// service.
    ///
    /// # Errors
    ///
    /// Les refus du service.
    pub fn next_entry(
        &mut self,
        dir: Handle,
        after: &[u8],
        name: &mut [u8; NAME_MAX],
    ) -> Result<Option<DirEntry>, FsError> {
        self.client
            .next_entry(dir, after, name)
            .map(|entry| {
                entry.map(|e| DirEntry {
                    len: e.len,
                    meta: e.meta,
                })
            })
            .map_err(|e| FsError::from_client(&e))
    }

    /// Une poignée du noyau neuve vers ce service, bornée au dossier
    /// `path` (chemin de son sous-arbre) et à ce qu'il contient, en
    /// écriture seulement si `write` : à monter dans l'espace de noms d'un
    /// enfant (`CommandExt::mount`). Jamais plus que la poignée d'où elle
    /// vient.
    ///
    /// # Errors
    ///
    /// [`FsError::PermissionDenied`] (écriture demandée sans l'avoir),
    /// [`FsError::NotADirectory`], [`FsError::NotFound`],
    /// [`FsError::Unsupported`] (service qui ne dérive pas)…
    pub fn derive(&mut self, path: &[u8], write: bool) -> Result<u64, FsError> {
        let path = resolve(path)?;
        self.client
            .derive(path.as_bytes(), write)
            .map_err(|e| FsError::from_client(&e))
    }

    /// Renonce à la poignée dérivée par laquelle ces fichiers parlent :
    /// elle, ses copies (chez un enfant) et ce qui en est dérivé cessent
    /// de servir, et le service reprend sa place.
    ///
    /// # Errors
    ///
    /// [`FsError::PermissionDenied`] pour une poignée qui n'est pas
    /// dérivée ; les échecs du transport.
    pub fn release(&mut self) -> Result<(), FsError> {
        self.client.release().map_err(|e| FsError::from_client(&e))
    }

    /// Ferme `handle`.
    ///
    /// # Errors
    ///
    /// Les refus du service.
    pub fn close(&mut self, handle: Handle) -> Result<(), FsError> {
        self.client
            .close(handle)
            .map_err(|e| FsError::from_client(&e))
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod volume_tests;
