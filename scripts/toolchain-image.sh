#!/usr/bin/env bash
# Fabrique le volume de la chaîne sous Silex : un volume Ardoise dont le
# dossier `toolchain` porte `bin/rustc` (scripts/chaine.sh --rustc),
# `bin/wild` (l'éditeur de liens, toolchain/wild, construit ici),
# `bin/silex-as` (l'assembleur, toolchain/silex-as, construit ici) et ce
# que `rustc` lit sous `/toolchain` (sa racine par défaut, le `sysroot`) :
# les bibliothèques de la cible `lib/rustlib/x86_64-unknown-silex/lib/`
# (`*.rlib`, `*.rmeta`) de la chaîne (scripts/chaine.sh). `pyrite-toolchaind`
# le sert en lecture seule (scripts/silex-run.sh, PYRITE_TOOLCHAIN=1).
#
# Le volume est reproductible : identifiant et date fixes.
#
# L'outil de l'hôte `ardoise` (mkfs) est construit depuis le clone épinglé
# par ardoise.rev (scripts/ardoise.sh).
#
# Usage : scripts/toolchain-image.sh   (écrit target/chaine/toolchain.img)
#
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
target=x86_64-unknown-silex
libs="target/chaine/src/build/x86_64-unknown-linux-gnu/stage1/lib/rustlib/$target/lib"
compgen -G "$libs/libstd-*.rlib" >/dev/null || {
    echo "toolchain-image : $libs sans libstd (scripts/chaine.sh)" >&2
    exit 2
}
rustc_silex=target/chaine/rustc-silex/bin/rustc
[[ -f "$rustc_silex" ]] || {
    echo "toolchain-image : $rustc_silex absent (scripts/chaine.sh --rustc)" >&2
    exit 2
}
# L'éditeur de liens : libwild et getrandom corrigés (scripts/crates.sh),
# construit pour la cible par la voie légère.
scripts/crates.sh >/dev/null
scripts/std.sh toolchain/wild >/dev/null
scripts/std.sh toolchain/silex-as >/dev/null
scripts/std.sh toolchain/sbuild >/dev/null
wild=target/exemples/$target/release/wild
assembler=target/exemples/$target/release/silex-as
sbuild=target/exemples/$target/release/sbuild
scripts/ardoise.sh
CARGO_TARGET_DIR="$root/target/ardoise-hote" \
    cargo build -q --manifest-path target/ardoise/Cargo.toml --locked --release -p ardoise
tree="target/chaine/toolchain-volume"
rm -rf "$tree"
dest="$tree/toolchain/lib/rustlib/$target/lib"
mkdir -p "$dest"
# Seulement les fichiers de la dernière construction, que x.py nomme dans
# son relevé (le dossier garde ceux des précédentes : deux `libstd-*`
# feraient refuser `std` à rustc).
stamp="target/chaine/src/build/x86_64-unknown-linux-gnu/stage1-std/$target/dist/.libstd-stamp"
tr '\0' '\n' <"$stamp" | sed -n 's|^t.*/||p' | grep -E '\.(rlib|rmeta)$' |
    while read -r name; do cp "$libs/$name" "$dest/"; done
mkdir -p "$tree/toolchain/bin"
cp "$rustc_silex" "$tree/toolchain/bin/rustc"
cp "$wild" "$tree/toolchain/bin/wild"
cp "$assembler" "$tree/toolchain/bin/silex-as"
cp "$sbuild" "$tree/toolchain/bin/sbuild"

# `core` et `alloc` du noyau (`x86_64-unknown-none`), d'après le relevé de
# `x.py`, qui ne les range pas dans la racine de l'étape 1 : copiés aussi
# dans la racine du `rustc` de l'hôte avec Cranelift, qui fait les `.rlib`
# attendues.
none=x86_64-unknown-none
built=target/chaine/src/build/x86_64-unknown-linux-gnu
none_stamp="$built/stage1-std/$none/dist/.libstd-stamp"
[[ -f "$none_stamp" ]] || {
    echo "toolchain-image : $none_stamp absent (scripts/chaine.sh)" >&2
    exit 2
}
none_dest="$tree/toolchain/lib/rustlib/$none/lib"
none_host="target/chaine/rustc-hote/lib/rustlib/$none/lib"
rm -rf "$none_host"
mkdir -p "$none_dest" "$none_host"
tr '\0' '\n' <"$none_stamp" | sed -n 's|^t||p' | grep -E '\.(rlib|rmeta)$' |
    while read -r file; do cp "$file" "$none_dest/" && cp "$file" "$none_host/"; done
compgen -G "$none_dest/libcore-*.rlib" >/dev/null || {
    echo "toolchain-image : pas de libcore pour $none" >&2
    exit 2
}
# L'assembleur de l'hôte dans la racine du `rustc` de l'hôte : Cranelift
# y assemble `global_asm!` par `silex-as`, comme sous Silex (correctif
# 0004), et non par un `rustc` avec LLVM.
CARGO_TARGET_DIR="$root/target/silex-as-hote" \
    cargo build -q --manifest-path toolchain/silex-as/Cargo.toml --locked --release
cp target/silex-as-hote/release/silex-as target/chaine/rustc-hote/bin/silex-as

# `kernel-crate-on-silex` : l'espace de travail de Basalte (manifestes,
# bibliothèques de lib/), son plan, et les `.rlib` de `basalte-frame-alloc`,
# `basalte-cap` et de leurs dépendances faites sur l'hôte par le `rustc` de
# l'hôte avec Cranelift (target/chaine/rustc-hote), racine renommée
# `/basalte` des deux côtés.
essais="$tree/toolchain/essais"
basalte="$essais/basalte"
mkdir -p "$basalte/.cargo" "$essais/attendu"
cp target/basalte/Cargo.toml target/basalte/Cargo.lock "$basalte/"
cp target/basalte/.cargo/config.toml "$basalte/.cargo/"
cp -r target/basalte/lib "$basalte/lib"
CARGO_TARGET_DIR="$root/target/sbuild-hote" \
    cargo build -q --manifest-path toolchain/sbuild/Cargo.toml --locked --release
(cd target/basalte && "$root/target/sbuild-hote/release/sbuild" plan --target "$none") >"$basalte/sbuild-plan.json"
host_rustc="$root/target/chaine/rustc-hote/bin/rustc"
[[ -x "$host_rustc" ]] || {
    echo "toolchain-image : $host_rustc absent (scripts/chaine.sh --rustc)" >&2
    exit 2
}
host_build="$root/target/chaine/noyau-hote"
rm -rf "$host_build"
(cd "$basalte" && RUSTC_BOOTSTRAP=1 \
    RUSTFLAGS="-C relocation-model=static -Zcodegen-backend=cranelift --remap-path-prefix=$PWD=/basalte" \
    "$root/target/sbuild-hote/release/sbuild" build --target "$none" --release \
    -p basalte-frame-alloc -p basalte-cap --plan sbuild-plan.json \
    --target-dir "$host_build" --rustc "$host_rustc" >/dev/null)
cp "$host_build/$none/release/deps/"*.rlib "$essais/attendu/"

# `sbuild-build` : l'espace d'essai des scripts de construction
# (toolchain/sbuild/tests/scripts, `cfg-if` vendu), son plan, et les
# `.rlib` de la cible faites sur l'hôte par le même `rustc` avec Cranelift,
# racine renommée `/scripts-src` et dossier de construction `/cible` des
# deux côtés. Les scripts eux-mêmes sont liés pour Linux : le `rustc` de
# l'hôte reçoit la std de Linux de l'étape 1 et son éditeur de liens.
host_sysroot="$root/target/chaine/rustc-hote/lib/rustlib/x86_64-unknown-linux-gnu"
stage1="target/chaine/src/build/x86_64-unknown-linux-gnu/stage1/lib/rustlib/x86_64-unknown-linux-gnu"
mkdir -p "$host_sysroot/lib" "$host_sysroot/bin"
cp "$stage1/lib/"*.rlib "$stage1/lib/"*.rmeta "$host_sysroot/lib/" 2>/dev/null || true
compgen -G "$host_sysroot/lib/libstd-*.rlib" >/dev/null || {
    echo "toolchain-image : std de Linux absente de $stage1 (scripts/chaine.sh)" >&2
    exit 2
}
cp -r "$stage1/bin/gcc-ld" "$stage1/bin/rust-lld" "$host_sysroot/bin/"
scripts_src="$essais/scripts"
rm -rf "$scripts_src"
cp -r toolchain/sbuild/tests/scripts "$scripts_src"
(cd toolchain/sbuild/tests/scripts && "$root/target/sbuild-hote/release/sbuild" plan --target "$none") >"$scripts_src/sbuild-plan.json"
scripts_build="$root/target/chaine/scripts-hote"
rm -rf "$scripts_build"
mkdir -p "$essais/attendu-scripts"
(cd "$scripts_src" && RUSTC_BOOTSTRAP=1 \
    RUSTFLAGS="-Zcodegen-backend=cranelift --remap-path-prefix=$PWD=/scripts-src --remap-path-prefix=$scripts_build=/cible" \
    "$root/target/sbuild-hote/release/sbuild" build --target "$none" --release \
    --plan sbuild-plan.json --target-dir "$scripts_build" --rustc "$host_rustc" >/dev/null)
cp "$scripts_build/$none/release/deps/"*.rlib "$essais/attendu-scripts/"

# `kernel-tests-on-silex` : l'espace de travail de Basalte entier, sources
# seules (ni plan, ni `target/`, ni `.git`) : `sbuild` y fait son plan.
complet="$essais/basalte-complet"
rm -rf "$complet"
mkdir -p "$complet"
tar -C target/basalte --exclude=./target --exclude=./.git --exclude=./docs -cf - . |
    tar -C "$complet" -xf -
out="target/chaine/toolchain.img"
rm -f "$out"
# Taille : les fichiers en blocs de 4 Kio, un huitième de plus pour les
# métadonnées, et 1 024 blocs (l'estimation de `mkfs`, prévue pour un
# volume qui grandit, triplerait la taille de l'image de démarrage).
blocks=$(($(du -s --block-size=4096 "$tree" | cut -f1) * 9 / 8 + 1024))
target/ardoise-hote/release/ardoise mkfs "$tree" "$out" --blocks "$blocks" \
    --uuid 70797269746574746f6f6c636861696e --time 0 >/dev/null
echo "toolchain-image : $out ($(du -h "$out" | cut -f1), $(ls "$dest" | wc -l) bibliothèques, bin/rustc, bin/wild, bin/silex-as et bin/sbuild, $(ls "$essais/attendu" | wc -l) bibliothèques du noyau attendues)"
