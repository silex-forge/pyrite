//! Écrit dans OUT_DIR la table produite par `scripts-outil` (construit pour
//! l'hôte, avec `hote`), et règle `rustc`.
use std::fmt::Write as _;

fn main() {
    let mut table = [0u32; 8];
    let len = scripts_outil::squares(8, &mut table);
    let limit: u32 = std::fs::read_to_string("data/limite.txt")
        .expect("data/limite.txt")
        .trim()
        .parse()
        .expect("limite");
    let mut code = String::from("/// Carrés, calculés par le script.\npub const SQUARES: &[u32] = &[");
    for v in &table[..len] {
        if *v <= limit {
            write!(code, "{v}, ").unwrap();
        }
    }
    code.push_str("];\n");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    std::fs::write(std::path::Path::new(&out).join("carres.rs"), code).expect("write");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=data/limite.txt");
    println!("cargo::rustc-check-cfg=cfg(scripts_gen)");
    println!("cargo::rustc-cfg=scripts_gen");
    println!("cargo::rustc-env=SCRIPTS_GEN_LIMIT={limit}");
    println!("cargo::metadata=limit={limit}");
}
