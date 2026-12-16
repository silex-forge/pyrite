#!/usr/bin/env bash
# Construit `core`, `alloc` et `std` pour x86_64-unknown-silex, et avec eux
# un programme d'exemple (par défaut `exemples/hello`).
#
# Voie légère du jalon 4.1 (conception de l'étape 4, 9) : `rustc` n'est pas
# reconstruit. Les sources de `library/` de la chaîne stable épinglée
# (composant `rust-src`) sont copiées dans target/library, la série
# toolchain/patches/*.patch y est appliquée dans l'ordre, et Cargo les
# construit par `-Zbuild-std`. `RUSTC_BOOTSTRAP=1` n'est posé que pour
# cette commande : la chaîne stable refuse sinon `-Zbuild-std` et une
# spécification de cible en JSON. La reconstruction complète de `rustc`
# avec la cible intégrée vient au jalon 5.1.
#
# La copie est refaite quand la série, la chaîne ou ce script changent
# (empreinte dans target/library/.pyrite-empreinte) ; sinon elle est
# gardée. Les objets de la cible sont jetés quand `silex-rt-std`, les
# révisions épinglées ou la cible changent (empreinte dans
# target/exemples/x86_64-unknown-silex/.pyrite-sources) : Cargo ne le
# verrait pas.
#
# Avec PYRITE_CHAINE=1, la chaîne reconstruite par `x.py`
# (scripts/chaine.sh, liée à rustup sous le nom `pyrite`) remplace la voie
# légère : cible intégrée, `std` déjà construite, ni `-Zbuild-std` ni
# RUSTC_BOOTSTRAP ; les mêmes dossiers de sortie.
#
# Usage : scripts/std.sh [dossier d'un programme, défaut exemples/hello]
#         scripts/std.sh <dossier d'une crate> --test [arguments de cargo test…]
# Résultat : target/exemples/x86_64-unknown-silex/release/<programme> ;
# avec --test, `cargo test --release` de la crate pour la cible : `test`
# s'ajoute aux crates construites, et chaque exécutable d'essai est lancé
# sous Silex par scripts/silex-run.sh (le `runner` de Cargo pour la cible).
#
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
program_dir="${1:-exemples/hello}"
mode=build
if [[ "${2:-}" == "--test" ]]; then
    mode=test
    shift 2
fi

# `std` prend `basalte-sys` dans la copie épinglée de Basalte et
# `ardoise-proto` dans celle d'Ardoise.
scripts/basalte.sh
scripts/ardoise.sh

sysroot="$(rustc --print sysroot)"
source="$sysroot/lib/rustlib/src/rust/library"
[[ -d "$source/std" ]] || {
    echo "sources de library/ absentes : composant rust-src de la chaîne épinglée" >&2
    exit 1
}

library="$root/target/library"
stamp="$library/.pyrite-empreinte"
fingerprint="$(
    {
        rustc -vV
        sha256sum toolchain/patches/*.patch scripts/std.sh
    } | sha256sum | cut -d' ' -f1
)"
if [[ ! -f "$stamp" || "$(cat "$stamp")" != "$fingerprint" ]]; then
    rm -rf "$library"
    mkdir -p "$root/target"
    cp -r "$source" "$library"
    chmod -R u+w "$library"
    # Un dépôt local, pour voir d'un coup d'œil ce que la série change.
    git -C "$library" init -q
    git -C "$library" add -A
    git -C "$library" -c user.name=pyrite -c user.email=pyrite@localhost \
        commit -q -m "library/ de $(rustc -V)"
    for patch in toolchain/patches/*.patch; do
        git -C "$library" apply --whitespace=nowarn "$root/$patch" || {
            echo "le correctif $patch ne s'applique pas" >&2
            exit 1
        }
    done
    echo "$fingerprint" >"$stamp"
fi

target_spec="$root/toolchain/x86_64-unknown-silex.json"
# Cargo ne regarde pas les sources des crates de `-Zbuild-std` (elles sont
# « hors de l'espace de travail ») : un changement de `silex-rt-std`, des
# révisions épinglées ou de la cible ne reconstruirait pas `std`. Leur
# empreinte est gardée avec les objets de la cible, jetés quand elle
# change.
objects="$root/target/exemples/x86_64-unknown-silex"
sources="$(
    {
        echo "$fingerprint"
        find crates/silex-rt-std -type f -not -path '*/target/*' -print0 |
            sort -z | xargs -0 sha256sum
        sha256sum basalte.rev ardoise.rev "$target_spec"
        echo "chaîne ${PYRITE_CHAINE:-0}"
        # La `std` de la chaîne : reconstruite sans que `rustc -vV` change,
        # Cargo ne le verrait pas.
        if [[ "${PYRITE_CHAINE:-0}" == 1 ]]; then
            sha256sum "$(rustup run pyrite rustc --print sysroot)"/lib/rustlib/x86_64-unknown-silex/lib/*.rlib
        fi
    } | sha256sum | cut -d' ' -f1
)"
if [[ ! -f "$objects/.pyrite-sources" || "$(cat "$objects/.pyrite-sources")" != "$sources" ]]; then
    rm -rf "$objects"
    mkdir -p "$objects"
    echo "$sources" >"$objects/.pyrite-sources"
fi
# `__CARGO_TESTS_ONLY_SRC_ROOT` : le dossier `library/` que lit
# `-Zbuild-std` à la place de celui de la chaîne. Ni `libc` ni C :
# `memcpy`, `memmove`, `memset`, `memcmp` viennent de `compiler_builtins`
# (fonctionnalité `mem`).
#
# Aucun chemin de la machine de construction dans les binaires (messages
# de panique) : les sources sont renommées `/library`, `/pyrite`, `/cargo`.
sep=$'\x1f'
remap="--remap-path-prefix=$root=/pyrite"
remap+="$sep--remap-path-prefix=$library=/library"
remap+="$sep--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
if [[ "$mode" == test ]]; then
    # Ce que le `runner` emploie : Basalte et `ardoised` construits, le
    # lanceur construit pour la cible. Déjà construits quand
    # PYRITE_PREREQUIS_PRETS=1 (scripts/essais-tous.sh, qui lance plusieurs
    # crates à la fois, les construit une seule fois avant).
    if [[ "${PYRITE_PREREQUIS_PRETS:-0}" != 1 ]]; then
        scripts/basalte.sh --build
        scripts/ardoise.sh --build
        scripts/std.sh exemples/lanceur
    fi
    command=(test "$@")
    export CARGO_TARGET_X86_64_UNKNOWN_SILEX_RUNNER="$root/scripts/silex-run.sh"
else
    command=(build)
fi
if [[ "${PYRITE_CHAINE:-0}" == 1 ]]; then
    # Les essais de la chaîne : `test` est dans son sysroot.
    exec env CARGO_ENCODED_RUSTFLAGS="$remap" \
        RUSTUP_TOOLCHAIN=pyrite \
        CARGO_TARGET_DIR="$root/target/exemples" \
        cargo "${command[0]}" --manifest-path "$program_dir/Cargo.toml" --release \
        --target x86_64-unknown-silex "${command[@]:1}"
fi
CARGO_ENCODED_RUSTFLAGS="$remap" \
    RUSTC_BOOTSTRAP=1 \
    __CARGO_TESTS_ONLY_SRC_ROOT="$library" \
    CARGO_TARGET_DIR="$root/target/exemples" \
    cargo "${command[0]}" --manifest-path "$program_dir/Cargo.toml" --release \
    --target "$target_spec" \
    -Zbuild-std=std,panic_abort -Zbuild-std-features=compiler-builtins-mem \
    -Zjson-target-spec "${command[@]:1}"
