//! L'écriture contre le vrai service d'Ardoise (`ardoise-serve` sur un
//! volume en mémoire), comme sous Silex : le sous-arbre `home` donné au
//! processus, en écriture (appelant 1) ou en lecture seule (appelant 2).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects
)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ardoise_core::{BuildOptions, Dir, Entry, FsWriter, MemDevice, WriteOptions, build};
use ardoise_proto::{DATA_MAX, Words};
use ardoise_serve::{ArdoiseVolume, Server};

use super::*;

type Shared = Rc<RefCell<Server<ArdoiseVolume<MemDevice>>>>;

/// Transport en mémoire vers le service, pour l'appelant `caller`.
struct Loop {
    server: Shared,
    caller: u64,
}

impl Link for Loop {
    type Error = ();

    fn call(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize), ()> {
        Ok(self
            .server
            .borrow_mut()
            .serve(self.caller, words, data, 1_000, reply))
    }

    /// La poignée donnée est l'étiquette de la dérivation : l'appelant
    /// qu'elle désigne au service.
    fn call_taking(
        &mut self,
        words: Words,
        data: &[u8],
        reply: &mut [u8; DATA_MAX],
    ) -> Result<(Words, usize, Option<u64>), ()> {
        let mut server = self.server.borrow_mut();
        let (words, len) = server.serve(self.caller, words, data, 1_000, reply);
        Ok((words, len, server.take_given()))
    }
}

/// `home` porte `lisezmoi.txt` et `docs/` (vide) ; `system/` est hors
/// du sous-arbre.
fn volume() -> Shared {
    let docs = Dir::new();
    let home = Dir {
        entries: BTreeMap::from([
            (b"lisezmoi.txt".to_vec(), Entry::File(b"bonjour".to_vec())),
            (b"docs".to_vec(), Entry::Dir(docs)),
        ]),
    };
    let root = Dir {
        entries: BTreeMap::from([
            (b"home".to_vec(), Entry::Dir(home)),
            (b"system".to_vec(), Entry::Dir(Dir::new())),
        ]),
    };
    let mut device = MemDevice::new(1024);
    let options = BuildOptions {
        total_blocks: 1024,
        uuid: [7; 16],
        time: 1,
        reserved_blocks: None,
    };
    build(&mut device, &root, &options).unwrap();
    let writer = FsWriter::mount(device, WriteOptions::default()).unwrap();
    let mut server = Server::new(ArdoiseVolume::new(writer));
    server.grant(1, b"home", true).unwrap();
    server.grant(2, b"home", false).unwrap();
    Rc::new(RefCell::new(server))
}

fn files(server: &Shared, caller: u64) -> Files<Loop> {
    Files::new(Loop {
        server: Rc::clone(server),
        caller,
    })
}

fn read_all(files: &mut Files<Loop>, path: &[u8]) -> Vec<u8> {
    let (file, size) = files.open_file(path).unwrap();
    let mut out = vec![0; usize::try_from(size).unwrap()];
    let mut done = 0;
    while done < out.len() {
        let n = files.read(file, done as u64, &mut out[done..]).unwrap();
        assert!(n > 0);
        done += n;
    }
    files.close(file).unwrap();
    out
}

const WRITE_NEW: Access = Access {
    read: false,
    write: true,
    create: true,
    create_new: false,
    truncate: true,
};

#[test]
fn creates_writes_and_reads_back_over_several_messages() {
    let server = volume();
    let mut fs = files(&server, 1);
    let data: Vec<u8> = (0..2000u32).map(|i| (i % 253) as u8).collect();
    let (file, size) = fs.open(b"/docs/sortie.bin", WRITE_NEW).unwrap();
    assert_eq!(size, 0);
    fs.write(file, 0, &data).unwrap();
    fs.write(file, 2000, b"fin").unwrap();
    fs.close(file).unwrap();
    let mut expected = data.clone();
    expected.extend_from_slice(b"fin");
    assert_eq!(read_all(&mut fs, b"/docs/sortie.bin"), expected);
    // Seul le sous-arbre est touché : vu par un autre appelant aussi.
    assert_eq!(
        read_all(&mut files(&server, 2), b"docs/sortie.bin"),
        expected
    );
}

#[test]
fn truncate_on_open_and_set_len() {
    let server = volume();
    let mut fs = files(&server, 1);
    let (file, size) = fs.open(b"lisezmoi.txt", WRITE_NEW).unwrap();
    assert_eq!(size, 0, "vidé à l'ouverture");
    fs.write(file, 0, b"0123456789").unwrap();
    fs.set_len(file, 4).unwrap();
    fs.close(file).unwrap();
    assert_eq!(read_all(&mut fs, b"lisezmoi.txt"), b"0123");
    let keep = Access {
        truncate: false,
        create: false,
        ..WRITE_NEW
    };
    let (file, size) = fs.open(b"lisezmoi.txt", keep).unwrap();
    assert_eq!(size, 4, "gardé sans `truncate`");
    fs.close(file).unwrap();
}

#[test]
fn create_new_refuses_an_existing_name_and_absent_files_need_create() {
    let server = volume();
    let mut fs = files(&server, 1);
    let new = Access {
        create_new: true,
        ..WRITE_NEW
    };
    assert_eq!(fs.open(b"lisezmoi.txt", new), Err(FsError::AlreadyExists));
    let existing_only = Access {
        create: false,
        ..WRITE_NEW
    };
    assert_eq!(
        fs.open(b"absent.txt", existing_only),
        Err(FsError::NotFound)
    );
    let (file, _) = fs.open(b"neuf.txt", new).unwrap();
    fs.close(file).unwrap();
    assert_eq!(fs.stat_path(b"neuf.txt").unwrap().size, 0);
}

#[test]
fn directories_rename_and_remove() {
    let server = volume();
    let mut fs = files(&server, 1);
    fs.make_dir(b"/projet").unwrap();
    assert_eq!(fs.make_dir(b"projet"), Err(FsError::AlreadyExists));
    assert_eq!(fs.make_dir(b"absent/sous"), Err(FsError::NotFound));
    let (file, _) = fs.open(b"projet/a.txt", WRITE_NEW).unwrap();
    fs.write(file, 0, b"a").unwrap();
    fs.close(file).unwrap();
    // Renommer remplace une cible de même genre, comme `std::fs::rename`.
    fs.rename(b"projet/a.txt", b"lisezmoi.txt").unwrap();
    assert_eq!(read_all(&mut fs, b"lisezmoi.txt"), b"a");
    assert_eq!(fs.stat_path(b"projet/a.txt"), Err(FsError::NotFound));
    assert_eq!(fs.remove_file(b"projet"), Err(FsError::IsADirectory));
    fs.remove_file(b"lisezmoi.txt").unwrap();
    assert_eq!(fs.stat_path(b"lisezmoi.txt"), Err(FsError::NotFound));
    let (file, _) = fs.open(b"projet/b.txt", WRITE_NEW).unwrap();
    fs.close(file).unwrap();
    assert_eq!(fs.remove_dir(b"projet"), Err(FsError::DirectoryNotEmpty));
    assert_eq!(fs.remove_dir(b"projet/b.txt"), Err(FsError::NotADirectory));
    fs.remove_file(b"projet/b.txt").unwrap();
    fs.remove_dir(b"projet").unwrap();
    assert_eq!(fs.stat_path(b"projet"), Err(FsError::NotFound));
}

#[test]
fn nothing_leaves_the_subtree_nor_a_read_only_grant() {
    let server = volume();
    let mut fs = files(&server, 1);
    assert_eq!(fs.open(b"../system/x", WRITE_NEW), Err(FsError::NotFound));
    assert_eq!(fs.make_dir(b"../x"), Err(FsError::NotFound));
    assert_eq!(fs.rename(b"lisezmoi.txt", b"../x"), Err(FsError::NotFound));
    let mut read_only = files(&server, 2);
    assert!(read_only.open(b"neuf.txt", WRITE_NEW).is_err());
    assert!(read_only.make_dir(b"d").is_err());
    assert!(read_only.remove_file(b"lisezmoi.txt").is_err());
    assert_eq!(read_all(&mut read_only, b"lisezmoi.txt"), b"bonjour");
}

#[test]
fn sync_validates() {
    let server = volume();
    let mut fs = files(&server, 1);
    let (file, _) = fs.open(b"a", WRITE_NEW).unwrap();
    fs.write(file, 0, b"x").unwrap();
    fs.sync().unwrap();
    fs.close(file).unwrap();
}

#[test]
fn an_open_without_access_mode_is_refused() {
    let server = volume();
    let mut fs = files(&server, 1);
    let none = Access {
        read: false,
        write: false,
        create: false,
        create_new: false,
        truncate: false,
    };
    assert_eq!(fs.open(b"lisezmoi.txt", none), Err(FsError::InvalidInput));
    let read = Access { read: true, ..none };
    let (file, size) = fs.open(b"lisezmoi.txt", read).unwrap();
    assert_eq!(size, 7);
    fs.close(file).unwrap();
}

#[test]
fn create_or_truncate_without_write_is_refused() {
    let read = Access {
        read: true,
        write: false,
        create: false,
        create_new: false,
        truncate: false,
    };
    for access in [
        Access {
            create: true,
            ..read
        },
        Access {
            create_new: true,
            ..read
        },
        Access {
            truncate: true,
            ..read
        },
    ] {
        assert_eq!(access.flags(), None);
    }
    assert_eq!(read.flags(), Some(OpenFlags::READ));
    let all = Access {
        write: true,
        create_new: true,
        truncate: true,
        ..read
    };
    assert_eq!(
        all.flags(),
        Some(
            OpenFlags::WRITE
                .union(OpenFlags::CREATE)
                .union(OpenFlags::EXCLUSIVE)
                .union(OpenFlags::TRUNCATE)
        )
    );
}

#[test]
fn derived_handles_see_only_their_directory_and_rights() {
    let server = volume();
    server.borrow_mut().allow_derive();
    let mut fs = files(&server, 1);
    fs.make_dir(b"docs/sortie").unwrap();
    // Le dossier en lecture seule : on y lit, on n'y écrit pas, on n'en
    // sort pas.
    let source = fs.derive(b"/", false).unwrap();
    let mut seen = files(&server, source);
    assert_eq!(read_all(&mut seen, b"lisezmoi.txt"), b"bonjour");
    assert!(seen.open(b"neuf.txt", WRITE_NEW).is_err());
    assert_eq!(
        seen.derive(b"docs", true),
        Err(FsError::PermissionDenied),
        "jamais plus que la poignée d'origine"
    );
    // Le dossier de sortie en écriture : seul lui.
    let out = fs.derive(b"docs/sortie", true).unwrap();
    let mut written = files(&server, out);
    let (file, _) = written.open(b"carres.rs", WRITE_NEW).unwrap();
    written.write(file, 0, b"[0, 1]").unwrap();
    written.close(file).unwrap();
    assert_eq!(read_all(&mut fs, b"docs/sortie/carres.rs"), b"[0, 1]");
    assert_eq!(
        written.stat_path(b"../../lisezmoi.txt"),
        Err(FsError::NotFound)
    );
    assert_eq!(
        fs.derive(b"lisezmoi.txt", false),
        Err(FsError::NotADirectory)
    );
    // Rendue, la poignée ne sert plus ; la poignée d'origine ne se rend pas.
    written.release().unwrap();
    assert!(files(&server, out).stat_path(b"carres.rs").is_err());
    assert_eq!(fs.release(), Err(FsError::PermissionDenied));
    // Un service qui ne dérive pas refuse.
    let plain = volume();
    assert_eq!(
        files(&plain, 1).derive(b"docs", false),
        Err(FsError::Unsupported)
    );
}
