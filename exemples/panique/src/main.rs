//! Programme `std` qui panique : le message de panique va au journal par
//! `stderr`, puis `abort` termine le processus (code `EXIT_PANIC`), qu'`init`
//! compte comme l'échec du service `check`.
//!
//! Le scénario attend `std: before the panic`, puis
//! `std: thread 'main' (1) panicked at …`, puis `std: on purpose`, puis
//! `init: check std failed` ; jamais `std: after the panic`.

fn main() {
    println!("before the panic");
    let values = vec![1u8, 2, 3];
    if values.len() == 3 {
        panic!("on purpose");
    }
    println!("after the panic");
}
