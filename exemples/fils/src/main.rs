//! Programme `std` pour Silex qui crée des fils et les synchronise.
//!
//! Le scénario `std-fils` attend au journal du noyau, signées `std:` :
//! - `spawn and join: 42, name ouvrier` ;
//! - `mutex: 4 threads x 10000 = 40000` ;
//! - `thread_local: own values, .tdata copied, 4 destructors run` ;
//! - `condvar: 100 items handed over` ;
//! - `rwlock: 4 readers and a writer agree` ;
//! - `once: initialised once by 8 threads` ;
//! - `park: woken by unpark` ;
//! - `channel: 1000 messages from 4 threads` ;
//! - `scope: borrowed sum 5050` ;
//! - `sleep: 4 threads slept together` ;
//! - `slots: 200 spawned and joined, 60 detached reclaimed` ;
//! - `stack: 4 MiB granted, 1 GiB refused (InvalidInput)` ;
//! - `hashmap: random keys differ between threads` ;
//! - `fs: 4 threads x 25 reads, same text` ;
//! - `available_parallelism: <n> (kernel count)` (compte du noyau) ;
//! - `mutex uncontended: … ns per lock and unlock` (mesure) ;
//!
//! puis `std: bye` sur `stderr` et la fin avec 0. Tout écart finit avec 1,
//! la raison au journal.

use std::cell::Cell;
use std::collections::VecDeque;
use std::hash::BuildHasher;
use std::hint::black_box;
use std::io::ErrorKind;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, Once, RwLock};
use std::thread;
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            eprintln!("bye");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("FAILED {why}");
            ExitCode::FAILURE
        }
    }
}

/// Vérifie `ok`, sinon l'échec `what`.
fn check(ok: bool, what: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.to_string()) }
}

/// Le résultat d'un fil rejoint.
fn joined<T>(handle: thread::JoinHandle<T>) -> Result<T, String> {
    handle.join().map_err(|_| "a thread panicked".to_string())
}

fn spawned<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<thread::JoinHandle<T>, String> {
    thread::Builder::new()
        .spawn(f)
        .map_err(|e| format!("spawn: {e} ({:?})", e.kind()))
}

fn run() -> Result<(), String> {
    spawn_and_join()?;
    mutex()?;
    locals()?;
    condvar()?;
    rwlock()?;
    once()?;
    park()?;
    channel()?;
    scope()?;
    sleep()?;
    slots()?;
    stack()?;
    hashmap()?;
    files()?;
    match thread::available_parallelism() {
        Err(e) => return Err(format!("available_parallelism: {e:?}")),
        Ok(n) => println!("available_parallelism: {n} (kernel count)"),
    }
    uncontended();
    Ok(())
}

fn spawn_and_join() -> Result<(), String> {
    let answer = joined(spawned(|| 6 * 7)?)?;
    let name = thread::Builder::new()
        .name("ouvrier".into())
        .spawn(|| thread::current().name().map(str::to_owned))
        .map_err(|e| format!("named spawn: {e}"))?;
    let name = joined(name)?.unwrap_or_default();
    check(answer == 42 && name == "ouvrier", "spawn and join")?;
    println!("spawn and join: {answer}, name {name}");
    Ok(())
}

fn mutex() -> Result<(), String> {
    let counter = Arc::new(Mutex::new(0u64));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let counter = Arc::clone(&counter);
            spawned(move || {
                for _ in 0..10_000 {
                    *counter.lock().unwrap_or_else(|e| e.into_inner()) += 1;
                }
            })
        })
        .collect::<Result<_, _>>()?;
    for h in handles {
        joined(h)?;
    }
    let total = *counter.lock().map_err(|_| "poisoned")?;
    check(total == 40_000, &format!("mutex: {total} instead of 40000"))?;
    println!("mutex: 4 threads x 10000 = {total}");
    Ok(())
}

static DROPS: AtomicU64 = AtomicU64::new(0);

/// Compte ses destructions : une par fil qui l'a touchée.
struct Tracker;

impl Drop for Tracker {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Ordering::SeqCst);
    }
}

thread_local! {
    static COUNT: Cell<u64> = const { Cell::new(0) };
    // Un pointeur dans `.tdata` : relogé par le chargeur, recopié par fil.
    static NAME: Cell<&'static str> = const { Cell::new("initial") };
    static TRACKER: Tracker = const { Tracker };
}

fn locals() -> Result<(), String> {
    NAME.with(|n| n.set("main"));
    COUNT.with(|c| c.set(7));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            spawned(|| {
                TRACKER.with(|_| {});
                for _ in 0..1000 {
                    COUNT.with(|c| c.set(c.get() + 1));
                }
                (COUNT.with(Cell::get), NAME.with(Cell::get))
            })
        })
        .collect::<Result<_, _>>()?;
    for h in handles {
        let (count, name) = joined(h)?;
        check(count == 1000, &format!("thread_local: count {count}"))?;
        check(name == "initial", &format!("thread_local: name {name}"))?;
    }
    check(
        COUNT.with(Cell::get) == 7,
        "thread_local: main's value changed",
    )?;
    check(NAME.with(Cell::get) == "main", "thread_local: main's name")?;
    let drops = DROPS.load(Ordering::SeqCst);
    check(drops == 4, &format!("thread_local: {drops} destructors"))?;
    println!("thread_local: own values, .tdata copied, {drops} destructors run");
    Ok(())
}

fn condvar() -> Result<(), String> {
    let queue = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
    let consumer = {
        let queue = Arc::clone(&queue);
        spawned(move || {
            let (items, ready) = &*queue;
            let mut got = 0u64;
            let mut sum = 0u64;
            while got < 100 {
                let mut items = items.lock().unwrap_or_else(|e| e.into_inner());
                while items.is_empty() {
                    items = ready.wait(items).unwrap_or_else(|e| e.into_inner());
                }
                while let Some(item) = items.pop_front() {
                    sum += item;
                    got += 1;
                }
            }
            sum
        })?
    };
    for item in 1..=100u64 {
        let (items, ready) = &*queue;
        items.lock().map_err(|_| "poisoned")?.push_back(item);
        ready.notify_one();
        if item % 10 == 0 {
            thread::yield_now();
        }
    }
    let sum = joined(consumer)?;
    check(sum == 5050, &format!("condvar: sum {sum}"))?;
    // Une attente bornée sans réveil finit à l'échéance.
    let (items, ready) = &*queue;
    let guard = items.lock().map_err(|_| "poisoned")?;
    let (guard, timeout) = ready
        .wait_timeout(guard, Duration::from_millis(5))
        .map_err(|_| "poisoned")?;
    drop(guard);
    check(
        timeout.timed_out(),
        "condvar: wait_timeout did not time out",
    )?;
    println!("condvar: 100 items handed over");
    Ok(())
}

fn rwlock() -> Result<(), String> {
    let pair = Arc::new(RwLock::new((0u64, 0u64)));
    let writer = {
        let pair = Arc::clone(&pair);
        spawned(move || {
            for i in 1..=2000u64 {
                let mut p = pair.write().unwrap_or_else(|e| e.into_inner());
                *p = (i, 2 * i);
            }
        })?
    };
    let readers: Vec<_> = (0..4)
        .map(|_| {
            let pair = Arc::clone(&pair);
            spawned(move || {
                let mut torn = 0u64;
                for _ in 0..2000 {
                    let p = pair.read().unwrap_or_else(|e| e.into_inner());
                    if p.1 != 2 * p.0 {
                        torn += 1;
                    }
                }
                torn
            })
        })
        .collect::<Result<_, _>>()?;
    joined(writer)?;
    for r in readers {
        check(joined(r)? == 0, "rwlock: a reader saw a torn pair")?;
    }
    check(
        *pair.read().map_err(|_| "poisoned")? == (2000, 4000),
        "rwlock: last write",
    )?;
    println!("rwlock: 4 readers and a writer agree");
    Ok(())
}

fn once() -> Result<(), String> {
    static INIT: Once = Once::new();
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let handles: Vec<_> = (0..8)
        .map(|_| {
            spawned(|| {
                INIT.call_once(|| {
                    RUNS.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(2));
                });
            })
        })
        .collect::<Result<_, _>>()?;
    for h in handles {
        joined(h)?;
    }
    let runs = RUNS.load(Ordering::SeqCst);
    check(
        runs == 1 && INIT.is_completed(),
        &format!("once: {runs} runs"),
    )?;
    println!("once: initialised once by 8 threads");
    Ok(())
}

fn park() -> Result<(), String> {
    static GO: AtomicBool = AtomicBool::new(false);
    let parked = spawned(|| {
        while !GO.load(Ordering::Acquire) {
            thread::park();
        }
    })?;
    thread::sleep(Duration::from_millis(5));
    GO.store(true, Ordering::Release);
    parked.thread().unpark();
    joined(parked)?;
    println!("park: woken by unpark");
    Ok(())
}

fn channel() -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let senders: Vec<_> = (0..4u64)
        .map(|t| {
            let tx = tx.clone();
            spawned(move || {
                for i in 0..250 {
                    let _ = tx.send(t * 1000 + i);
                }
            })
        })
        .collect::<Result<_, _>>()?;
    drop(tx);
    let got: Vec<u64> = rx.iter().collect();
    for s in senders {
        joined(s)?;
    }
    check(
        got.len() == 1000,
        &format!("channel: {} messages", got.len()),
    )?;
    println!("channel: {} messages from 4 threads", got.len());
    Ok(())
}

fn scope() -> Result<(), String> {
    let values: Vec<u64> = (1..=100).collect();
    let (low, high) = values.split_at(50);
    let sum = thread::scope(|s| {
        let a = s.spawn(|| low.iter().sum::<u64>());
        let b = s.spawn(|| high.iter().sum::<u64>());
        a.join().unwrap_or(0) + b.join().unwrap_or(0)
    });
    check(sum == 5050, &format!("scope: {sum}"))?;
    println!("scope: borrowed sum {sum}");
    Ok(())
}

fn sleep() -> Result<(), String> {
    let start = Instant::now();
    let handles: Vec<_> = (0..4)
        .map(|_| spawned(|| thread::sleep(Duration::from_millis(100))))
        .collect::<Result<_, _>>()?;
    for h in handles {
        joined(h)?;
    }
    let took = start.elapsed();
    check(
        took >= Duration::from_millis(100) && took < Duration::from_millis(350),
        &format!("sleep: 4 x 100 ms took {took:?}"),
    )?;
    println!("sleep: 4 threads slept together");
    Ok(())
}

fn slots() -> Result<(), String> {
    for i in 0..200u64 {
        check(joined(spawned(move || i + 1)?)? == i + 1, "slots: result")?;
    }
    // 60 fils détachés : leurs places reviennent aux créations suivantes.
    static ENDED: AtomicU64 = AtomicU64::new(0);
    for _ in 0..60 {
        drop(spawned(|| {
            ENDED.fetch_add(1, Ordering::SeqCst);
        })?);
    }
    while ENDED.load(Ordering::SeqCst) < 60 {
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(Duration::from_millis(5));
    // 20 à la fois : sans les places rendues, 60 + 20 dépasseraient 64.
    let handles: Vec<_> = (0..20)
        .map(|_| spawned(|| thread::sleep(Duration::from_millis(5))))
        .collect::<Result<_, _>>()?;
    for h in handles {
        joined(h)?;
    }
    println!("slots: 200 spawned and joined, 60 detached reclaimed");
    Ok(())
}

fn stack() -> Result<(), String> {
    let big = thread::Builder::new()
        .stack_size(4 << 20)
        .spawn(|| {
            let buffer = black_box([1u8; 3 << 20]);
            buffer.iter().map(|&b| u64::from(b)).sum::<u64>()
        })
        .map_err(|e| format!("4 MiB stack: {e}"))?;
    check(joined(big)? == 3 << 20, "stack: 3 MiB on the stack")?;
    let kind = match thread::Builder::new().stack_size(1 << 30).spawn(|| ()) {
        Ok(_) => return Err("stack: 1 GiB accepted".into()),
        Err(e) => e.kind(),
    };
    check(
        kind == ErrorKind::InvalidInput,
        &format!("stack: 1 GiB {kind:?}"),
    )?;
    println!("stack: 4 MiB granted, 1 GiB refused ({kind:?})");
    Ok(())
}

fn hashmap() -> Result<(), String> {
    let hash = || std::hash::RandomState::new().hash_one(42u64);
    let here = hash();
    let there = joined(spawned(hash)?)?;
    check(here != there, "hashmap: same keys in two threads")?;
    println!("hashmap: random keys differ between threads");
    Ok(())
}

fn files() -> Result<(), String> {
    let expected = std::fs::read_to_string("/Bienvenue.txt").map_err(|e| format!("fs: {e}"))?;
    let expected = Arc::new(expected);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let expected = Arc::clone(&expected);
            spawned(move || {
                (0..25).all(|_| {
                    std::fs::read_to_string("/Bienvenue.txt").is_ok_and(|t| t == *expected)
                })
            })
        })
        .collect::<Result<_, _>>()?;
    for h in handles {
        check(joined(h)?, "fs: a thread read something else")?;
    }
    println!("fs: 4 threads x 25 reads, same text");
    Ok(())
}

fn uncontended() {
    let lock = Mutex::new(0u64);
    let rounds = 1_000_000u32;
    let start = Instant::now();
    for _ in 0..rounds {
        *black_box(&lock).lock().unwrap_or_else(|e| e.into_inner()) += 1;
    }
    let ns = start.elapsed().as_nanos() / u128::from(rounds);
    println!("mutex uncontended: {ns} ns per lock and unlock");
}
