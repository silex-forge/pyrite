//! Reproducteur pour Basalte : `fils` fils allouent et libèrent des blocs
//! de tailles variées, `tours` fois chacun ; le programme dit le temps
//! écoulé. Arguments : `<fils> <tours>` (4 et 200 000 par défaut).
use std::hint::black_box;
use std::thread;
use std::time::Instant;

fn churn(turns: usize, seed: usize) {
    let mut kept: Vec<Vec<u8>> = Vec::with_capacity(8);
    for turn in 0..turns {
        let size = 16 + (turn.wrapping_mul(2_654_435_761).wrapping_add(seed) % 2032);
        let block = vec![turn as u8; size];
        if kept.len() == 8 {
            kept.swap_remove(turn % 8);
        }
        kept.push(black_box(block));
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let threads: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(4);
    let turns: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(200_000);
    let start = Instant::now();
    let workers: Vec<_> = (0..threads)
        .map(|seed| thread::spawn(move || churn(turns, seed)))
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    println!(
        "tas: {threads} fils, {turns} tours chacun, {} ms",
        start.elapsed().as_millis()
    );
}
