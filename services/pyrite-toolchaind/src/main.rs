//! `pyrite-toolchaind` : le service de fichiers de la chaîne de Pyrite
//! sous Silex — la `std` de la cible (et ce que `rustc` lit sous
//! `/toolchain`) servie **en lecture seule** par le protocole `SFS1`
//! d'Ardoise.
//!
//! Manifeste :
//!
//! ```text
//! caps = [receive+tag, boot-image, log]
//! ```
//!
//! - Le volume est la section `.pyrite_volume` de son propre exécutable,
//!   entrée `pyrite-toolchaind` de l'image de démarrage : un volume Ardoise
//!   fabriqué sur l'hôte (`ardoise mkfs`, scripts/toolchain-image.sh),
//!   dont le dossier `toolchain` porte la chaîne, ajouté par `objcopy`
//!   (scripts/silex-run.sh). Une section que le chargeur ne charge pas :
//!   l'image de démarrage de Basalte n'accepte que des exécutables.
//! - Il est lu en place, dans les pages de l'image de démarrage projetées
//!   en lecture seule (capacité `boot-image`) : rien n'est copié, et le
//!   périphérique n'écrit pas. Il se dit non durable, si bien
//!   qu'`ardoise-core` monte le volume **en lecture seule** : toute
//!   modification est refusée (`ReadOnly`) avant d'atteindre le
//!   périphérique.
//! - Tout appelant que le manifeste autorise reçoit le dossier `toolchain`
//!   en lecture seule ; un client peut en dériver une poignée bornée à un
//!   de ses dossiers (`receive+tag`), toujours en lecture seule.
//!
//! La logique du protocole et des droits est celle d'Ardoise
//! (`ardoise-serve`, `ardoise-boucle`) ; ce fichier ne fait que trouver
//! le volume et le donner.
#![no_std]
#![no_main]

extern crate alloc;

use ardoise_boucle::serve_derivable;
use ardoise_core::{BlockDevice, BlockDeviceMut, FsWriter, IoError, WriteOptions};
use ardoise_format::Block;
use ardoise_rt::{Buffer, EXIT_KERNEL, Line};
use ardoise_serve::{ArdoiseVolume, Server};
use basalte_bootimg::Image;
use basalte_sys::heap::{ProcessHeap, heap_words};
use basalte_sys::start::{Cap, start_block};
use basalte_sys::{ACCESS_READ, INIT_SELF, MAX_MAP_PAGES, handle_info, memory_map, process_exit};

/// Borne du tas : les tables du volume monté (le volume reste en place).
const HEAP_BYTES: usize = 8 << 20;

#[global_allocator]
static HEAP: ProcessHeap<{ heap_words(HEAP_BYTES) }> = ProcessHeap::new();

/// Poignée de départ : le point de réception (première capacité).
const ENDPOINT: u64 = 2;

/// L'entrée de l'image de démarrage qui porte le volume : ce service.
const VOLUME_ENTRY: &str = "pyrite-toolchaind";

/// La section de l'exécutable qui porte le volume.
const VOLUME_SECTION: &[u8] = b".pyrite_volume";

/// Le dossier du volume donné aux clients.
const GRANTED: &[u8] = b"toolchain";

/// Code de sortie : volume absent ou illisible.
const EXIT_VOLUME: u64 = 2;

const PAGE: u64 = 4096;
const ME: u64 = INIT_SELF as u64;
/// Où l'image de démarrage est projetée.
const IMAGE_VA: u64 = 1 << 40;

/// Taille d'un bloc du volume.
const BLOCK_BYTES: usize = core::mem::size_of::<Block>();

fn fail(why: &[u8], code: u64) -> ! {
    Line::new()
        .text(b"pyrite-toolchaind: FAILED ")
        .text(why)
        .say();
    process_exit(code)
}

/// Le volume, lu en place dans l'image de démarrage.
struct ImageDevice(&'static [u8]);

impl BlockDevice for ImageDevice {
    fn block_count(&self) -> u64 {
        u64::try_from(self.0.len() / BLOCK_BYTES).unwrap_or(0)
    }

    fn read_block(&self, index: u64, buf: &mut Block) -> Result<(), IoError> {
        let start = usize::try_from(index)
            .ok()
            .and_then(|i| i.checked_mul(BLOCK_BYTES))
            .ok_or(IoError)?;
        let end = start.checked_add(BLOCK_BYTES).ok_or(IoError)?;
        buf.copy_from_slice(self.0.get(start..end).ok_or(IoError)?);
        Ok(())
    }
}

impl BlockDeviceMut for ImageDevice {
    /// Jamais appelé : le volume est monté en lecture seule.
    fn write_block(&mut self, _: u64, _: &Block) -> Result<(), IoError> {
        Err(IoError)
    }

    fn flush(&mut self) -> Result<(), IoError> {
        Err(IoError)
    }

    /// Non durable : `ardoise-core` monte alors le volume en lecture
    /// seule (`allow_volatile` faux).
    fn durable(&self) -> bool {
        false
    }
}

/// Les octets de la section `name` de l'exécutable ELF64 `elf` (en-têtes
/// de section lus avec bornes vérifiées) ; `None` si elle n'y est pas ou
/// si l'en-tête est incohérent.
fn section<'a>(elf: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let u16_at = |at: usize| {
        Some(u16::from_le_bytes(
            elf.get(at..at.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let u32_at = |at: usize| {
        Some(u32::from_le_bytes(
            elf.get(at..at.checked_add(4)?)?.try_into().ok()?,
        ))
    };
    let u64_at = |at: usize| {
        Some(u64::from_le_bytes(
            elf.get(at..at.checked_add(8)?)?.try_into().ok()?,
        ))
    };
    let usize_of = |v: u64| usize::try_from(v).ok();
    if elf.get(..4)? != b"\x7fELF" || elf.get(4)? != &2 {
        return None;
    }
    let shoff = usize_of(u64_at(0x28)?)?;
    let entsize = usize::from(u16_at(0x3A)?);
    let count = usize::from(u16_at(0x3C)?);
    let strndx = usize::from(u16_at(0x3E)?);
    let header = |i: usize| shoff.checked_add(i.checked_mul(entsize)?);
    let bytes_of = |h: usize| {
        let offset = usize_of(u64_at(h.checked_add(0x18)?)?)?;
        let size = usize_of(u64_at(h.checked_add(0x20)?)?)?;
        elf.get(offset..offset.checked_add(size)?)
    };
    let names = bytes_of(header(strndx)?)?;
    (0..count).find_map(|i| {
        let h = header(i)?;
        let at = usize_of(u64::from(u32_at(h)?))?;
        let found = names.get(at..)?.split(|&b| b == 0).next()?;
        if found == name { bytes_of(h) } else { None }
    })
}

/// L'image de démarrage, projetée en lecture seule. Capacités :
/// `boot-image` (`handle_info`, `memory_map` chez soi).
fn boot_image(word: u64) -> Image<'static> {
    // SAFETY: ce processus est un service lancé par `init`, `word` est son
    // mot de départ.
    #[allow(unsafe_code)]
    let block = unsafe { start_block(word) }.unwrap_or_else(|_| fail(b"start block", EXIT_KERNEL));
    let Some(boot) = block.handle(Cap::BootImage).map(u64::from) else {
        fail(b"no boot-image capability", EXIT_KERNEL)
    };
    let pages = handle_info(boot, 0).map_or(0, |i| i.bytes / PAGE);
    let mut done = 0u64;
    while done < pages {
        let n = pages.saturating_sub(done).min(MAX_MAP_PAGES);
        let va = done.saturating_mul(PAGE).saturating_add(IMAGE_VA);
        if memory_map(ME, boot, va, done, n, ACCESS_READ).is_err() {
            fail(b"boot image map", EXIT_KERNEL);
        }
        done = done.saturating_add(n);
    }
    let len = usize::try_from(pages.saturating_mul(PAGE)).unwrap_or(0);
    // SAFETY: `pages` pages projetées en lecture seule à l'instant, jamais
    // retirées : l'image vit autant que le processus.
    #[allow(unsafe_code)]
    let bytes = unsafe { core::slice::from_raw_parts(IMAGE_VA as *const u8, len) };
    Image::parse(bytes).unwrap_or_else(|_| fail(b"boot image parse", EXIT_KERNEL))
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
    let image = boot_image(word);
    let Some(entry) = image.find(VOLUME_ENTRY) else {
        fail(b"no pyrite-toolchaind in the boot image", EXIT_VOLUME)
    };
    let Some(bytes) = section(image.bytes(&entry), VOLUME_SECTION) else {
        fail(b"no .pyrite_volume section", EXIT_VOLUME)
    };
    let options = WriteOptions {
        // Le périphérique se dit non durable : monté en lecture seule.
        allow_volatile: false,
        max_pending: 0,
    };
    let Ok(fs) = FsWriter::mount(ImageDevice(bytes), options) else {
        fail(b"volume not mounted", EXIT_VOLUME)
    };
    let mut server = Server::new(ArdoiseVolume::new(fs));
    if server.grant_others(GRANTED, false).is_err() {
        fail(b"toolchain not granted", EXIT_VOLUME);
    }
    Line::new()
        .text(b"pyrite-toolchaind: read-only volume of ")
        .decimal(u64::try_from(bytes.len() / 1024).unwrap_or(0))
        .text(b" KiB, serving toolchain")
        .say();
    let buffer = core::cell::RefCell::new(buffer);
    serve_derivable(
        b"pyrite-toolchaind",
        ENDPOINT,
        &buffer,
        &mut server,
        |_, _| {},
    )
}
