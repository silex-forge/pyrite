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
wild=target/exemples/$target/release/wild
assembler=target/exemples/$target/release/silex-as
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
out="target/chaine/toolchain.img"
rm -f "$out"
# Taille : les fichiers en blocs de 4 Kio, un huitième de plus pour les
# métadonnées, et 1 024 blocs (l'estimation de `mkfs`, prévue pour un
# volume qui grandit, triplerait la taille de l'image de démarrage).
blocks=$(($(du -s --block-size=4096 "$tree" | cut -f1) * 9 / 8 + 1024))
target/ardoise-hote/release/ardoise mkfs "$tree" "$out" --blocks "$blocks" \
    --uuid 70797269746574746f6f6c636861696e --time 0 >/dev/null
echo "toolchain-image : $out ($(du -h "$out" | cut -f1), $(ls "$dest" | wc -l) bibliothèques, bin/rustc, bin/wild et bin/silex-as)"
