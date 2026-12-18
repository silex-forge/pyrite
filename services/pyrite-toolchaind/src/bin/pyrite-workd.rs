//! `pyrite-workd` : un volume de travail en mémoire pour la chaîne de
//! Pyrite sous Silex — là où `sbuild` écrit ses constructions quand le
//! volume d'`ardoised` (8 Mio) n'y suffit pas.
//!
//! Manifeste :
//!
//! ```text
//! caps = [receive+tag, log]
//! quota = 112M
//! ```
//!
//! - Un volume Ardoise de [`VOLUME_BLOCKS`] blocs (64 Mio), formaté à
//!   chaque démarrage, vide : rien n'y survit à l'arrêt, et le
//!   périphérique le dit (non durable, monté avec `allow_volatile`).
//! - Tout appelant que le manifeste autorise reçoit sa racine en lecture
//!   et écriture ; un client peut en dériver une poignée bornée à un de
//!   ses dossiers (`receive+tag`).
//!
//! La logique du protocole et des droits est celle d'Ardoise
//! (`ardoise-serve`, `ardoise-boucle`) ; ce fichier ne fait que fabriquer
//! le volume et le donner.
#![no_std]
#![no_main]

extern crate alloc;

use alloc::collections::BTreeMap;

use ardoise_boucle::serve_derivable;
use ardoise_core::{
    BlockDevice, BlockDeviceMut, BuildOptions, Dir, Entry, FsWriter, IoError, MemDevice,
    WriteOptions, build,
};
use ardoise_format::Block;
use ardoise_rt::{Buffer, EXIT_KERNEL, Line};
use ardoise_serve::{ArdoiseVolume, Server};
use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::{clock_now, process_exit};

/// Taille du volume : 16 384 blocs, 64 Mio.
const VOLUME_BLOCKS: u64 = 16_384;

/// Borne du tas : le volume lui-même, plus ses tables et les écritures en
/// attente.
const HEAP_BYTES: usize = 80 << 20;

#[global_allocator]
static HEAP: ProcessHeap<{ heap_words(HEAP_BYTES) }> = ProcessHeap::new();

/// Écritures gardées avant validation d'une génération.
const PENDING_BYTES: u64 = 4 << 20;

/// Poignée de départ : le point de réception (première capacité).
const ENDPOINT: u64 = 2;

/// Le dossier du volume donné aux clients.
const GRANTED: &[u8] = b"work";

/// Code de sortie : volume impossible à fabriquer.
const EXIT_VOLUME: u64 = 2;

fn fail(why: &[u8], code: u64) -> ! {
    Line::new().text(b"pyrite-workd: FAILED ").text(why).say();
    process_exit(code)
}

/// Le volume en mémoire : rien de ce qu'il reçoit n'est durable, et il
/// le dit.
struct RamDisk(MemDevice);

impl BlockDevice for RamDisk {
    fn block_count(&self) -> u64 {
        self.0.block_count()
    }

    fn read_block(&self, index: u64, buf: &mut Block) -> Result<(), IoError> {
        self.0.read_block(index, buf)
    }
}

impl BlockDeviceMut for RamDisk {
    fn write_block(&mut self, index: u64, data: &Block) -> Result<(), IoError> {
        self.0.write_block(index, data)
    }

    fn flush(&mut self) -> Result<(), IoError> {
        self.0.flush()
    }

    fn durable(&self) -> bool {
        false
    }
}

/// Formate le volume (un dossier `work` vide), le monte, et donne `work`
/// à tous, en écriture.
fn volume(now: u64) -> Server<ArdoiseVolume<RamDisk>> {
    let mut disk = RamDisk(MemDevice::new(VOLUME_BLOCKS));
    let mut root = BTreeMap::new();
    root.insert(GRANTED.to_vec(), Entry::Dir(Dir::new()));
    let options = BuildOptions {
        total_blocks: VOLUME_BLOCKS,
        // Un volume d'un démarrage : identifiant fixe, daté de l'horloge.
        uuid: *b"pyrite-travail\0\0",
        time: now,
        reserved_blocks: None,
    };
    if build(&mut disk, &Dir { entries: root }, &options).is_err() {
        fail(b"volume not built", EXIT_VOLUME);
    }
    let options = WriteOptions {
        // Décision explicite : ce volume n'est pas durable, et c'est dit.
        allow_volatile: true,
        max_pending: PENDING_BYTES,
    };
    let Ok(writer) = FsWriter::mount(disk, options) else {
        fail(b"volume not mounted", EXIT_VOLUME)
    };
    let mut server = Server::new(ArdoiseVolume::new(writer));
    if server.grant_others(GRANTED, true).is_err() {
        fail(b"work not granted", EXIT_VOLUME);
    }
    server
}

// Le point d'entrée que `basalte-sys` appelle doit garder son nom, et le
// tampon de messages se prend au mot de départ.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn basalte_main(word: u64, _: u64) -> ! {
    // SAFETY: `word` est le mot de départ donné par `init` à ce fil, le
    // fil initial ; aucun autre `Buffer` n'est construit.
    let Some(buffer) = (unsafe { Buffer::new(word) }) else {
        fail(b"no message buffer", EXIT_KERNEL)
    };
    let Ok(now) = clock_now(0) else {
        fail(b"clock", EXIT_KERNEL)
    };
    let mut server = volume(now);
    Line::new()
        .text(b"pyrite-workd: memory volume of ")
        .decimal(VOLUME_BLOCKS.saturating_mul(4))
        .text(b" KiB, serving work")
        .say();
    let buffer = core::cell::RefCell::new(buffer);
    serve_derivable(b"pyrite-workd", ENDPOINT, &buffer, &mut server, |_, _| {})
}
