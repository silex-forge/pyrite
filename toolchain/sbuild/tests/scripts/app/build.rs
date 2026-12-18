//! Lit ses fonctionnalités, la cible et la métadonnée de `gen`. Sous
//! Silex, essaie aussi de sortir de son bac à sable et dit ce qu'il a vu.
use std::path::Path;

fn kind<T>(result: std::io::Result<T>, ok: &str) -> String {
    match result {
        Ok(_) => ok.to_owned(),
        Err(e) => format!("{:?}", e.kind()),
    }
}

fn main() {
    let double = std::env::var_os("CARGO_FEATURE_DOUBLE").is_some();
    let arch = std::env::var("CARGO_CFG_TARGET_ARCH").expect("CARGO_CFG_TARGET_ARCH");
    let limit = std::env::var("DEP_GEN_LIMIT").expect("DEP_GEN_LIMIT");
    println!("cargo::rustc-env=SCRIPTS_APP=double={double},arch={arch},limit={limit}");
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::consts::OS == "silex" {
        let out = std::env::var("OUT_DIR").expect("OUT_DIR");
        let toolchain = kind(std::fs::metadata("/toolchain/bin/rustc"), "visible");
        let source = kind(std::fs::read("build.rs"), "readable");
        let intrusion = kind(std::fs::write("intrus.txt", "x"), "written");
        let own = kind(std::fs::write(Path::new(&out).join("vu.txt"), "x"), "written");
        println!(
            "cargo::warning=sandbox: toolchain {toolchain}, source {source}, \
             source write {intrusion}, OUT_DIR write {own}"
        );
    }
}
