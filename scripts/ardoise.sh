#!/usr/bin/env bash
# Pose Ardoise, à la révision de `ardoise.rev`, dans target/ardoise :
#
# - `std::fs` y prend `ardoise-proto`, le protocole de fichiers d'Ardoise
#   (client sans allocation, sans appel au noyau), dépendance de `std` par
#   sa fonctionnalité `rustc-dep-of-std` (exigence amont A16, publiée par
#   Ardoise 0.14.1) ;
# - le scénario `std-fs` y construit `ardoised`, le service de fichiers
#   (volume en mémoire), contre le Basalte et le Quartz qu'Ardoise épingle
#   (`basalte.rev`, `quartz.rev` de la copie), clonés dans
#   target/ardoise/target comme le fait Ardoise.
#
# Sources : PYRITE_ARDOISE_SOURCE, sinon le dépôt frère `../ardoise`,
# sinon le dépôt public ; de même PYRITE_BASALTE_SOURCE et
# PYRITE_QUARTZ_SOURCE pour les clones d'Ardoise. Aucun dépôt source n'est
# modifié.
#
# Usage : scripts/ardoise.sh [--build]
#   sans option : la copie seulement (rapide) ;
#   --build : en plus, `ardoised` pour x86_64-unknown-none (lourd : sous
#   un plafond de mémoire sur une machine partagée).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
source scripts/commun.sh

# Source d'un dépôt frère : variable d'environnement, dépôt voisin, ou
# dépôt public.
source_of() {
    local var="$1" name="$2"
    if [[ -n "${!var:-}" ]]; then
        echo "${!var}"
    elif [[ -d "$root/../$name/.git" ]]; then
        echo "$root/../$name"
    else
        echo "https://github.com/silex-forge/$name.git"
    fi
}

# Copie `dir` de `source` à la révision écrite dans `rev_file`.
checkout() {
    local source="$1" dir="$2" rev_file="$3" rev
    rev="$(tr -d '[:space:]' <"$rev_file")"
    [[ "$rev" =~ ^[0-9a-f]{40}$ ]] || {
        echo "$rev_file : 40 chiffres hexadécimaux attendus" >&2
        exit 1
    }
    if [[ ! -d "$dir/.git" ]]; then
        mkdir -p "$(dirname "$dir")"
        reseau git clone -q "$source" "$dir"
    fi
    if [[ "$(git -C "$dir" rev-parse HEAD)" != "$rev" ]]; then
        git -C "$dir" checkout -q -- .
        reseau git -C "$dir" fetch -q "$source"
        git -C "$dir" checkout -q --detach "$rev"
    fi
}

copy=target/ardoise
checkout "$(source_of PYRITE_ARDOISE_SOURCE ardoise)" "$copy" ardoise.rev

[[ "${1:-}" == "--build" ]] || exit 0

checkout "$(source_of PYRITE_BASALTE_SOURCE basalte)" "$copy/target/basalte" "$copy/basalte.rev"
checkout "$(source_of PYRITE_QUARTZ_SOURCE quartz)" "$copy/target/quartz" "$copy/quartz.rev"
sep=$'\x1f'
CARGO_TARGET_DIR="$root/target/ardoise-services" \
    CARGO_ENCODED_RUSTFLAGS="-C${sep}relocation-model=pie${sep}-C${sep}link-arg=-zseparate-loadable-segments" \
    cargo build --manifest-path "$copy/services/Cargo.toml" --locked --release \
    --target x86_64-unknown-none -p ardoised
echo "ardoised : target/ardoise-services/x86_64-unknown-none/release/ardoised"
# Le service de la chaîne de Pyrite, construit de même contre ces crates.
CARGO_TARGET_DIR="$root/target/pyrite-services" \
    CARGO_ENCODED_RUSTFLAGS="-C${sep}relocation-model=pie${sep}-C${sep}link-arg=-zseparate-loadable-segments" \
    cargo build --manifest-path services/pyrite-toolchaind/Cargo.toml --locked --release \
    --target x86_64-unknown-none
echo "pyrite-toolchaind : target/pyrite-services/x86_64-unknown-none/release/pyrite-toolchaind"
echo "pyrite-workd : target/pyrite-services/x86_64-unknown-none/release/pyrite-workd"
