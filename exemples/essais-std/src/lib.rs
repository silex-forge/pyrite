//! Essais de la `std` de Silex écrits comme des essais Rust ordinaires
//! (`#[test]`, `#[should_panic]`, `#[ignore]`), lancés par `cargo test`
//! sous Silex (`scripts/std.sh exemples/essais-std --test`) et sur l'hôte :
//! `scripts/essais.sh` compare les deux listes, essai par essai.
//!
//! Seul ce qui dépend de la machine change de valeur, jamais de nom ni
//! d'issue : le fichier lu (`/Bienvenue.txt` du service d'Ardoise sous
//! Silex, le manifeste de la crate sur l'hôte).

/// Un fichier qui existe sous Silex (service d'Ardoise) et sur l'hôte.
pub const KNOWN_FILE: &str = if cfg!(target_os = "silex") {
    "/Bienvenue.txt"
} else {
    concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")
};

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
    use std::io::{Cursor, Read, Seek, SeekFrom, Write};
    use std::sync::{Arc, Condvar, Mutex, RwLock, mpsc};
    use std::time::{Duration, Instant, SystemTime};

    #[test]
    fn collections_agree() {
        let v: Vec<u32> = (1..=100).collect();
        assert_eq!(v.iter().sum::<u32>(), 5050);
        let mut map: HashMap<String, usize> = HashMap::new();
        for word in "le silex et la pyrite et le silex".split(' ') {
            *map.entry(word.to_string()).or_default() += 1;
        }
        assert_eq!(map["silex"], 2);
        let tree: BTreeMap<_, _> = map.iter().collect();
        assert_eq!(tree.keys().next().map(|k| k.as_str()), Some("et"));
        let set: HashSet<u8> = [1, 2, 2, 3].into_iter().collect();
        assert_eq!(set.len(), 3);
        let mut deque: VecDeque<i32> = VecDeque::new();
        deque.push_front(1);
        deque.push_back(2);
        assert_eq!(deque.into_iter().collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn formatting() {
        assert_eq!(
            format!("{:>6.2}|{:#x}|{:?}", 3.14159, 255, "é"),
            "  3.14|0xff|\"é\""
        );
        assert_eq!(format!("{:08b}", 5u8), "00000101");
        assert_eq!(1.5e10f64.to_string(), "15000000000");
    }

    #[test]
    fn io_cursor() {
        let mut c = Cursor::new(Vec::new());
        c.write_all(b"bonjour silex").unwrap();
        c.seek(SeekFrom::Start(8)).unwrap();
        let mut s = String::new();
        c.read_to_string(&mut s).unwrap();
        assert_eq!(s, "silex");
    }

    #[test]
    fn fs_reads_a_known_file() {
        let text = std::fs::read_to_string(super::KNOWN_FILE).unwrap();
        assert!(!text.is_empty());
        let meta = std::fs::metadata(super::KNOWN_FILE).unwrap();
        assert!(meta.is_file());
        assert_eq!(meta.len() as usize, text.len());
    }

    #[test]
    fn fs_missing_file_is_not_found() {
        let e = std::fs::read("/pas/de/fichier/ici").unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn threads_join() {
        let handles: Vec<_> = (0..4u64)
            .map(|i| std::thread::spawn(move || i * i))
            .collect();
        let sum: u64 = handles.into_iter().map(|h| h.join().unwrap()).sum();
        assert_eq!(sum, 14);
    }

    #[test]
    fn mutex_and_condvar() {
        let pair = Arc::new((Mutex::new(0u32), Condvar::new()));
        let workers: Vec<_> = (0..4)
            .map(|_| {
                let pair = Arc::clone(&pair);
                std::thread::spawn(move || {
                    for _ in 0..1000 {
                        *pair.0.lock().unwrap() += 1;
                    }
                    pair.1.notify_all();
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        let guard = pair
            .1
            .wait_while(pair.0.lock().unwrap(), |n| *n < 4000)
            .unwrap();
        assert_eq!(*guard, 4000);
    }

    #[test]
    fn rwlock_and_channel() {
        let lock = RwLock::new(5);
        assert_eq!(*lock.read().unwrap(), 5);
        *lock.write().unwrap() += 1;
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            for i in 0..3 {
                let tx = tx.clone();
                s.spawn(move || tx.send(i).unwrap());
            }
        });
        drop(tx);
        assert_eq!(rx.iter().sum::<i32>() + *lock.read().unwrap(), 9);
    }

    thread_local! {
        static COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn thread_local_values() {
        COUNT.with(|c| c.set(7));
        let other = std::thread::spawn(|| COUNT.with(|c| c.get()))
            .join()
            .unwrap();
        assert_eq!((COUNT.with(|c| c.get()), other), (7, 0));
    }

    #[test]
    fn time_moves_forward() {
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        assert!(start.elapsed() >= Duration::from_millis(5));
        assert!(SystemTime::now() >= SystemTime::UNIX_EPOCH);
    }

    #[test]
    fn env_vars_and_args() {
        // SAFETY: essai seul à toucher cette variable.
        unsafe { std::env::set_var("PYRITE_ESSAI", "oui") };
        assert_eq!(std::env::var("PYRITE_ESSAI").as_deref(), Ok("oui"));
        // SAFETY: idem.
        unsafe { std::env::remove_var("PYRITE_ESSAI") };
        assert!(std::env::var("PYRITE_ESSAI").is_err());
        assert!(std::env::args().next().is_some());
        assert!(std::env::current_dir().unwrap().is_absolute());
    }

    #[test]
    fn instants_before_the_start() {
        // Un instant d'avant le démarrage de la machine se calcule : sous
        // Silex, un programme peut tourner moins d'une minute après lui.
        let now = std::time::Instant::now();
        let minute = std::time::Duration::from_secs(60);
        let earlier = now - minute;
        assert!(earlier < now);
        assert_eq!(now.duration_since(earlier), minute);
        assert_eq!(earlier.checked_duration_since(now), None);
        assert_eq!(earlier + minute, now);
    }

    #[test]
    fn instant_monotonic_across_threads() {
        // Même contrôle que `instant_monotonic_concurrent` des essais de
        // `std`, à 20 000 lectures par fil au lieu de 5 000 000 : chaque
        // lecture est un appel au noyau (`clock_now`, demande A24).
        let threads: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(|| {
                    let mut old = std::time::Instant::now();
                    for _ in 0..20_000 {
                        let new = std::time::Instant::now();
                        assert!(new >= old);
                        old = new;
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    fn temp_dir_and_path_lists() {
        // Jamais de panique : un dossier absolu (qui peut ne pas exister).
        assert!(std::env::temp_dir().is_absolute());
        let list: Vec<_> = std::env::split_paths("/a:/b/c::/d").collect();
        let expected: Vec<std::path::PathBuf> =
            ["/a", "/b/c", "", "/d"].iter().map(Into::into).collect();
        assert_eq!(list, expected);
        let joined = std::env::join_paths(["/a", "/b"]).unwrap();
        assert_eq!(joined, "/a:/b");
        assert!(std::env::join_paths(["/a:b"]).is_err());
    }

    #[test]
    fn process_id_is_known() {
        assert_ne!(std::process::id(), 0);
    }

    #[test]
    fn catch_unwind_catches() {
        let caught = std::panic::catch_unwind(|| panic!("caught"));
        assert!(caught.is_err());
    }

    #[test]
    #[should_panic(expected = "on purpose")]
    fn should_panic_is_honoured() {
        panic!("panic on purpose");
    }

    #[test]
    #[ignore = "fails on purpose: run with --ignored to see a failure"]
    fn fails_on_purpose() {
        assert_eq!(1 + 1, 3, "failure on purpose");
    }
}
