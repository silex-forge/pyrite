#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use super::*;
use std::sync::atomic::Ordering;

/// Mémoire d'un anneau, alignée sur 8.
struct Mem(Vec<u64>);

impl Mem {
    fn new(bytes: usize) -> Self {
        Self(vec![0; bytes / 8])
    }
    fn ring(&mut self) -> Ring {
        let bytes = self.0.len() * 8;
        // SAFETY: le vecteur, aligné sur 8, vit plus longtemps que l'anneau
        // et n'est touché que par lui.
        unsafe { Ring::new(self.0.as_mut_ptr().cast(), bytes) }.unwrap()
    }
}

#[test]
fn too_small_for_a_ring() {
    let mut m = Mem::new(64);
    // SAFETY: 64 octets à nous, alignés sur 8.
    assert!(unsafe { Ring::new(m.0.as_mut_ptr().cast(), 64) }.is_none());
    assert_eq!(Mem::new(72).ring().capacity(), 8);
}

#[test]
fn write_then_read_with_wrap_around() {
    let mut m = Mem::new(64 + 16);
    let ring = m.ring();
    let mut out = [0u8; 32];
    for round in 0..10u8 {
        let data: Vec<u8> = (0..11).map(|i| round * 16 + i).collect();
        assert_eq!(ring.write(&data), Step::Done(11));
        assert_eq!(ring.write(&data), Step::Done(5), "only the room left");
        assert_eq!(ring.write(&data), Step::WouldBlock);
        assert_eq!(ring.read(&mut out), Step::Done(16));
        assert_eq!(&out[..11], &data[..]);
        assert_eq!(&out[11..16], &data[..5]);
        assert_eq!(ring.read(&mut out), Step::WouldBlock);
    }
}

#[test]
fn end_of_file_after_the_data() {
    let mut m = Mem::new(128);
    let ring = m.ring();
    assert_eq!(ring.write(b"bye"), Step::Done(3));
    ring.close_writer();
    let mut out = [0u8; 8];
    assert_eq!(ring.read(&mut out), Step::Done(3));
    assert_eq!(ring.read(&mut out), Step::Closed);
    assert_eq!(ring.read(&mut []), Step::Done(0));
}

#[test]
fn a_closed_reader_breaks_the_pipe() {
    let mut m = Mem::new(128);
    let ring = m.ring();
    ring.close_reader();
    assert_eq!(ring.write(b"x"), Step::Closed);
}

#[test]
fn a_hostile_header_closes_the_pipe() {
    let mut m = Mem::new(64 + 16);
    let ring = m.ring();
    let h = ring.header();
    // Plus d'octets en attente que la capacité.
    h.written.store(100, Ordering::Relaxed);
    let mut out = [0u8; 64];
    assert_eq!(ring.read(&mut out), Step::Closed);
    assert_eq!(ring.write(b"x"), Step::Closed);
    // Lecteur en avance sur l'écrivain.
    h.written.store(5, Ordering::Relaxed);
    h.read.store(6, Ordering::Relaxed);
    assert_eq!(ring.read(&mut out), Step::Closed);
    // Positions près du maximum : copies toujours dans l'anneau.
    h.read.store(u64::MAX - 3, Ordering::Relaxed);
    h.written.store(u64::MAX - 3, Ordering::Relaxed);
    assert_eq!(ring.write(&[7; 16]), Step::Done(16));
    assert_eq!(ring.read(&mut out), Step::Done(16));
    assert!(out[..16].iter().all(|&b| b == 7));
}

#[test]
fn a_producer_and_a_consumer_agree() {
    let total: u64 = if cfg!(miri) { 2_000 } else { 1_000_000 };
    let mut m = Mem::new(64 + 64);
    let ring = m.ring();
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut next = 0u64;
            while next < total {
                let chunk: Vec<u8> = (next..total.min(next + 13)).map(|i| i as u8).collect();
                match ring.write(&chunk) {
                    Step::Done(n) => next += n as u64,
                    Step::WouldBlock => std::thread::yield_now(),
                    Step::Closed => panic!("closed"),
                }
            }
            ring.close_writer();
        });
        let mut seen = 0u64;
        let mut buf = [0u8; 7];
        loop {
            match ring.read(&mut buf) {
                Step::Done(n) => {
                    for &b in &buf[..n] {
                        assert_eq!(b, seen as u8);
                        seen += 1;
                    }
                }
                Step::WouldBlock => std::thread::yield_now(),
                Step::Closed => break,
            }
        }
        assert_eq!(seen, total);
    });
}
