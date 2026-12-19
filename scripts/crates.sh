#!/usr/bin/env bash
# Pose sous target/crates/<nom>-<version> les sources des crates
# ordinaires de essais/crates.txt, telles que publiées sur crates.io :
# l'archive `.crate` est prise par Cargo (`cargo fetch` d'un manifeste de
# passage), sa somme SHA-256 comparée à celle du fichier, puis elle est
# dépaquetée.
#
# Les crates de essais/crates-corrigees.txt (dépendances qui ne
# connaissent pas Silex) sont posées de même sous target/crates/corrigees/
# et reçoivent leur correctif local (toolchain/crates/) ; chaque crate
# essayée les prend par `[patch.crates-io]`. Au manifeste d'une crate
# essayée ne s'ajoutent que ces lignes et `[workspace]` (elle est sous
# target/, hors de l'espace de travail de Pyrite). Une copie déjà posée,
# avec les mêmes correctifs, est gardée.
#
# Usage : scripts/crates.sh   (écrit les dossiers des crates essayées)
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
source scripts/commun.sh
cargo_home="${CARGO_HOME:-$HOME/.cargo}"

lines() { grep -v '^#' "$1" | grep -v '^$' || true; }
mapfile -t tried < <(lines essais/crates.txt)
mapfile -t fixed < <(lines essais/crates-corrigees.txt)

fetch="$root/target/crates/.fetch"
mkdir -p "$fetch/src"
{
    printf '[package]\nname = "pyrite-crates-fetch"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n[workspace]\n[dependencies]\n'
    for entry in "${tried[@]}" "${fixed[@]}"; do
        read -r name version _ <<<"$entry"
        echo "${name}_${version//./_} = { package = \"$name\", version = \"=$version\" }"
    done
} >"$fetch/Cargo.toml"
touch "$fetch/src/lib.rs"
reseau cargo fetch -q --manifest-path "$fetch/Cargo.toml"

# Dépaquette `name-version` dans `parent`, somme vérifiée.
unpack() {
    local name="$1" version="$2" sum="$3" parent="$4"
    local archive got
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
    rm -rf "${parent:?}/$name-$version"
    mkdir -p "$parent"
    tar -xzf "$archive" -C "$parent"
}

# Les correctifs, et leur empreinte : une crate essayée est refaite quand
# elle change.
patches=""
for entry in "${fixed[@]}"; do
    read -r name version sum patch _ <<<"$entry"
    dir="$root/target/crates/corrigees/$name-$version"
    stamp="$(sha256sum "$patch" | cut -d' ' -f1)"
    if [[ ! -f "$dir/.pyrite-posee" || "$(cat "$dir/.pyrite-posee")" != "$stamp" ]]; then
        unpack "$name" "$version" "$sum" "$root/target/crates/corrigees"
        patch -s -p1 -d "$dir" <"$patch"
        echo "$stamp" >"$dir/.pyrite-posee"
    fi
    patches+="${name}_${version//./_} = { package = \"$name\", path = \"../corrigees/$name-$version\" }"$'\n'
done
fingerprint="$(printf '%s' "$patches" | sha256sum | cut -d' ' -f1)"

for entry in "${tried[@]}"; do
    read -r name version sum _ <<<"$entry"
    dir="$root/target/crates/$name-$version"
    if [[ ! -f "$dir/.pyrite-posee" || "$(cat "$dir/.pyrite-posee")" != "$fingerprint" ]]; then
        unpack "$name" "$version" "$sum" "$root/target/crates"
        {
            printf '\n# Ajouté par Pyrite : hors de tout espace de travail ; dépendances\n'
            printf '# corrigées pour Silex (essais/crates-corrigees.txt).\n[workspace]\n'
            [[ -n "$patches" ]] && printf '\n[patch.crates-io]\n%s' "$patches"
        } >>"$dir/Cargo.toml"
        echo "$fingerprint" >"$dir/.pyrite-posee"
    fi
    echo "target/crates/$name-$version"
done
