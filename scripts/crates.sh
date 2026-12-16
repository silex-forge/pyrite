#!/usr/bin/env bash
# Pose sous target/crates/<nom>-<version> les sources des crates
# ordinaires de essais/crates.txt, telles que publiées sur crates.io :
# l'archive `.crate` est prise par Cargo (`cargo fetch` d'un manifeste de
# passage), sa somme SHA-256 comparée à celle de essais/crates.txt, puis
# elle est dépaquetée ; seule une ligne `[workspace]` est ajoutée à son
# manifeste. Une copie déjà posée est gardée.
#
# Usage : scripts/crates.sh   (écrit les dossiers posés, un par ligne)
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"

mapfile -t entries < <(grep -v '^#' essais/crates.txt | grep -v '^$')
fetch="$root/target/crates/.fetch"
mkdir -p "$fetch/src"
{
    echo '[package]'
    echo 'name = "pyrite-crates-fetch"'
    echo 'version = "0.0.0"'
    echo 'edition = "2024"'
    echo 'publish = false'
    echo '[workspace]'
    echo '[dependencies]'
    for entry in "${entries[@]}"; do
        read -r name version _ <<<"$entry"
        echo "$name = \"=$version\""
    done
} >"$fetch/Cargo.toml"
touch "$fetch/src/lib.rs"
cargo fetch -q --manifest-path "$fetch/Cargo.toml"

for entry in "${entries[@]}"; do
    read -r name version sum _ <<<"$entry"
    dir="$root/target/crates/$name-$version"
    if [[ ! -f "$dir/.pyrite-posee" ]]; then
        archive="$(find "$cargo_home/registry/cache" -name "$name-$version.crate" -print -quit)"
        [[ -n "$archive" ]] || {
            echo "crates : $name-$version.crate introuvable" >&2
            exit 1
        }
        got="$(sha256sum "$archive" | cut -d' ' -f1)"
        [[ "$got" == "$sum" ]] || {
            echo "crates : $name-$version : somme $got, $sum attendue" >&2
            exit 1
        }
        rm -rf "$dir"
        tar -xzf "$archive" -C "$root/target/crates"
        printf '\n# Ajouté par Pyrite : hors de tout espace de travail.\n[workspace]\n' >>"$dir/Cargo.toml"
        touch "$dir/.pyrite-posee"
    fi
    echo "target/crates/$name-$version"
done
