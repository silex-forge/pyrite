#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects
)]

use super::*;
use ardoise_proto::{DATA_MAX, Reply, Request, Words};

/// Le contenu de `a.txt` : 600 octets, plus de deux messages.
fn a_txt() -> Vec<u8> {
    (0..600u32)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect()
}

/// Ce que le faux service fait de travers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    /// Toute liste rend la même entrée, sans avancer.
    StuckList,
    /// Une lecture rend plus d'octets que demandé.
    LongRead,
    /// Le transport échoue (service mort).
    Dead,
}

/// Faux service de fichiers, sur le vrai codage du protocole : la racine
/// porte `Documents/` (avec `b.txt`, 5 octets) et `a.txt`.
struct Fake {
    open: Vec<Vec<u8>>,
    calls: usize,
    fault: Fault,
}

impl Fake {
    fn new(fault: Fault) -> Self {
        Self {
            open: Vec::new(),
            calls: 0,
            fault,
        }
    }

    fn object(path: &[u8]) -> Option<(Kind, Vec<u8>)> {
        match path {
            b"" => Some((Kind::Directory, Vec::new())),
            b"Documents" => Some((Kind::Directory, Vec::new())),
            b"a.txt" => Some((Kind::File, a_txt())),
            b"Documents/b.txt" => Some((Kind::File, b"hello".to_vec())),
            _ => None,
        }
    }

    fn children(path: &[u8]) -> Vec<&'static [u8]> {
        match path {
            b"" => vec![b"Documents", b"a.txt"],
            b"Documents" => vec![b"b.txt"],
            _ => Vec::new(),
        }
    }

    fn meta(kind: Kind, path: &[u8], content: &[u8]) -> Metadata {
        let size = match kind {
            Kind::Directory => Self::children(path).len(),
            _ => content.len(),
        };
        Metadata {
            kind,
            size: u64::try_from(size).unwrap(),
            modified: 7,
        }
    }

    fn handle(&self, handle: Handle) -> Option<&Vec<u8>> {
        self.open
            .get(usize::try_from(handle.raw()).ok()?.checked_sub(1)?)
    }

    fn serve<'a>(&mut self, request: Request<'_>, scratch: &'a mut Vec<u8>) -> Reply<'a> {
        match request {
            Request::Open { path, flags } => {
                let Some((kind, content)) = Self::object(path) else {
                    return Reply::Refused(Status::NotFound);
                };
                let wanted = if flags.contains(OpenFlags::DIRECTORY) {
                    Kind::Directory
                } else {
                    Kind::File
                };
                if kind != wanted {
                    return Reply::Refused(if wanted == Kind::File {
                        Status::NotAFile
                    } else {
                        Status::NotADirectory
                    });
                }
                self.open.push(path.to_vec());
                let raw = u32::try_from(self.open.len()).unwrap();
                Reply::Opened {
                    handle: Handle::new(raw).unwrap(),
                    kind,
                    size: Self::meta(kind, path, &content).size,
                }
            }
            Request::Close { handle } => match self.handle(handle) {
                Some(_) => Reply::Done,
                None => Reply::Refused(Status::BadHandle),
            },
            Request::Read {
                handle,
                offset,
                len,
            } => {
                let Some(path) = self.handle(handle) else {
                    return Reply::Refused(Status::BadHandle);
                };
                let (_, content) = Self::object(path).unwrap();
                let start = usize::try_from(offset).unwrap().min(content.len());
                let mut end = (start + usize::from(len)).min(content.len());
                if self.fault == Fault::LongRead {
                    end = (start + usize::from(len) + 1).min(content.len());
                }
                *scratch = content[start..end].to_vec();
                Reply::Data(scratch)
            }
            Request::List { handle, after } => {
                let Some(path) = self.handle(handle).cloned() else {
                    return Reply::Refused(Status::BadHandle);
                };
                let children = Self::children(&path);
                let next = if self.fault == Fault::StuckList {
                    children.first().copied()
                } else {
                    children.into_iter().find(|name| *name > after)
                };
                match next {
                    None => Reply::End,
                    Some(name) => {
                        let mut full = path.clone();
                        if !full.is_empty() {
                            full.push(b'/');
                        }
                        full.extend_from_slice(name);
                        let (kind, content) = Self::object(&full).unwrap();
                        *scratch = name.to_vec();
                        Reply::Entry {
                            name: scratch,
                            meta: Self::meta(kind, &full, &content),
                        }
                    }
                }
            }
            Request::Stat { handle } => match self.handle(handle).cloned() {
                Some(path) => {
                    let (kind, content) = Self::object(&path).unwrap();
                    Reply::Meta(Self::meta(kind, &path, &content))
                }
                None => Reply::Refused(Status::BadHandle),
            },
            Request::StatPath { path } => match Self::object(path) {
                Some((kind, content)) => Reply::Meta(Self::meta(kind, path, &content)),
                None => Reply::Refused(Status::NotFound),
            },
            _ => Reply::Refused(Status::Denied),
        }
    }
}

impl Link for Fake {
    type Error = ();

    fn call(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize), ()> {
        self.calls += 1;
        if self.fault == Fault::Dead {
            return Err(());
        }
        let request = Request::decode(words, data).unwrap();
        let mut scratch = Vec::new();
        let answer = self.serve(request, &mut scratch);
        Ok(answer.encode(reply).unwrap())
    }
}

fn files(fault: Fault) -> Files<Fake> {
    Files::new(Fake::new(fault))
}

fn calls(files: &mut Files<Fake>) -> usize {
    files.client.link_mut().calls
}

#[test]
fn resolve_normalizes_within_the_subtree() {
    for (path, want) in [
        (&b""[..], &b""[..]),
        (b"/", b""),
        (b".", b""),
        (b"a/b", b"a/b"),
        (b"/a//./b/", b"a/b"),
        (b"a/../b", b"b"),
        (b"/a/b/../../c/./d", b"c/d"),
        (b"a/..", b""),
    ] {
        assert_eq!(resolve(path).unwrap().as_bytes(), want, "{path:?}");
    }
}

#[test]
fn resolve_never_leaves_the_subtree() {
    for path in [&b".."[..], b"/..", b"a/../..", b"/a/../../a", b"../x"] {
        assert_eq!(resolve(path), Err(FsError::NotFound), "{path:?}");
    }
}

#[test]
fn resolve_refuses_bad_names_and_long_paths() {
    assert_eq!(resolve(b"a\0b"), Err(FsError::InvalidFilename));
    assert_eq!(resolve(b"\xff"), Err(FsError::InvalidFilename));
    assert_eq!(resolve(&[b'n'; 256]), Err(FsError::InvalidFilename));
    // 255 octets : la borne exacte passe, un de plus est refusé.
    let mut path = vec![b'a'; 127];
    path.push(b'/');
    path.extend_from_slice(&[b'b'; 127]);
    assert_eq!(resolve(&path).unwrap().as_bytes().len(), 255);
    path.push(b'c');
    assert_eq!(resolve(&path), Err(FsError::InvalidFilename));
}

#[test]
fn reads_a_file_over_several_messages() {
    let mut files = files(Fault::None);
    let (file, size) = files.open_file(b"/a.txt").unwrap();
    assert_eq!(size, 600);
    let mut buf = vec![0u8; 1000];
    assert_eq!(files.read(file, 0, &mut buf).unwrap(), 600);
    assert_eq!(buf[..600], a_txt()[..]);
    assert_eq!(files.read(file, 590, &mut buf).unwrap(), 10);
    assert_eq!(files.read(file, 600, &mut buf).unwrap(), 0);
    assert_eq!(files.stat(file).unwrap().size, 600);
    files.close(file).unwrap();
}

#[test]
fn kinds_and_absence_are_refused() {
    let mut files = files(Fault::None);
    assert_eq!(files.open_file(b"/Documents"), Err(FsError::IsADirectory));
    assert_eq!(files.open_dir(b"/a.txt"), Err(FsError::NotADirectory));
    assert_eq!(files.open_file(b"/absent"), Err(FsError::NotFound));
    let before = calls(&mut files);
    assert_eq!(files.open_file(b"/../a.txt"), Err(FsError::NotFound));
    assert_eq!(calls(&mut files), before, "aucune demande ne part");
}

#[test]
fn lists_a_directory_in_order() {
    let mut files = files(Fault::None);
    let dir = files.open_dir(b"/").unwrap();
    let mut name = [0u8; NAME_MAX];
    let mut seen = Vec::new();
    let mut after = Vec::new();
    while let Some(entry) = files.next_entry(dir, &after, &mut name).unwrap() {
        after = name[..entry.len].to_vec();
        seen.push((after.clone(), entry.meta.kind, entry.meta.size));
    }
    assert_eq!(
        seen,
        vec![
            (b"Documents".to_vec(), Kind::Directory, 1),
            (b"a.txt".to_vec(), Kind::File, 600),
        ]
    );
}

#[test]
fn metadata_by_path() {
    let mut files = files(Fault::None);
    let meta = files.stat_path(b"Documents/../Documents/b.txt").unwrap();
    assert_eq!((meta.kind, meta.size, meta.modified), (Kind::File, 5, 7));
    assert_eq!(files.stat_path(b"/nope"), Err(FsError::NotFound));
}

#[test]
fn a_hostile_or_dead_service_gives_errors() {
    let mut stuck = files(Fault::StuckList);
    let dir = stuck.open_dir(b"").unwrap();
    let mut name = [0u8; NAME_MAX];
    assert!(stuck.next_entry(dir, b"", &mut name).unwrap().is_some());
    assert_eq!(
        stuck.next_entry(dir, b"Documents", &mut name),
        Err(FsError::InvalidData)
    );

    let mut long = files(Fault::LongRead);
    let (file, _) = long.open_file(b"a.txt").unwrap();
    let mut buf = [0u8; 10];
    assert_eq!(long.read(file, 0, &mut buf), Err(FsError::InvalidData));

    let mut dead = files(Fault::Dead);
    assert_eq!(dead.open_file(b"a.txt"), Err(FsError::Other));
}

#[test]
fn every_refusal_has_its_kind() {
    for (status, want) in [
        (Status::NotFound, FsError::NotFound),
        (Status::Exists, FsError::AlreadyExists),
        (Status::NotADirectory, FsError::NotADirectory),
        (Status::NotAFile, FsError::IsADirectory),
        (Status::NotEmpty, FsError::DirectoryNotEmpty),
        (Status::InvalidName, FsError::InvalidFilename),
        (Status::BadRequest, FsError::InvalidInput),
        (Status::NoSpace, FsError::StorageFull),
        (Status::QuotaExceeded, FsError::QuotaExceeded),
        (Status::ReadOnly, FsError::ReadOnlyFilesystem),
        (Status::TooLarge, FsError::FileTooLarge),
        (Status::Denied, FsError::PermissionDenied),
        (Status::Corrupted, FsError::InvalidData),
        (Status::Unsupported, FsError::Unsupported),
        (Status::TooManyHandles, FsError::Other),
    ] {
        assert_eq!(FsError::from_status(status), want, "{status:?}");
        assert!(!want.message().is_empty());
    }
}
