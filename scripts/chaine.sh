#!/usr/bin/env bash
# La chaîne de Pyrite : Rust 1.96.0 reconstruit sur l'hôte par `x.py`,
# depuis l'archive de sources officielle, avec la cible
# x86_64-unknown-silex intégrée au compilateur et la `std` de Silex.
#
# 1. pose : l'archive rustc-1.96.0-src.tar.xz (static.rust-lang.org),
#    somme SHA-256 comparée à celle écrite ici, dépaquetée sous
#    target/chaine/src ; correctifs du compilateur
#    (toolchain/compilateur/, la cible intégrée) et de `library/`
#    (toolchain/patches/, ceux de la voie légère) ; chemin de
#    `silex-rt-std` rendu relatif à cet arbre ; Cargo.lock de `library/`
#    complété hors ligne (seulement des dépendances par chemin) ;
#    toolchain/bootstrap.toml copié. Refaite quand l'un d'eux change
#    (empreinte).
# 2. construction : `x.py build --stage 1` de `library` pour l'hôte et pour
#    Silex, puis `cargo` ; la chaîne est liée à rustup sous le nom
#    `pyrite` (`rustup toolchain link`), cargo compris.
#
# 3. avec --essais : `x.py test library/std` pour Silex, les essais
#    unitaires de `std` (src/) et ceux de std/tests, chaque exécutable
#    lancé sous Silex par scripts/silex-run.sh (le `runner` de la cible),
#    sans les essais sautés de essais/exclusions.txt (crates `std` et
#    `stdtests`). PYRITE_SANS_KVM et PYRITE_SMP passent au `runner`.
#
# Usage : scripts/chaine.sh [--pose | --essais]
#         (--pose : l'étape 1 seulement)
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire (LLVM, rustc). Variable : PYRITE_JOBS (12 par défaut).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
version=1.96.0
archive_sum=b99ce16cdf0ecfc761b585ac84d131b46733465a02f8ecd0ff2de9713c62ee09
work="$root/target/chaine"
tree="$work/src"
archive="$work/rustc-$version-src.tar.xz"
jobs="${PYRITE_JOBS:-12}"

scripts/basalte.sh
scripts/ardoise.sh

fingerprint="$(
    sha256sum toolchain/compilateur/*.patch toolchain/patches/*.patch \
        toolchain/bootstrap.toml scripts/chaine.sh basalte.rev ardoise.rev |
        sha256sum | cut -d' ' -f1
)"
if [[ ! -f "$tree/.pyrite-empreinte" || "$(cat "$tree/.pyrite-empreinte")" != "$fingerprint" ]]; then
    mkdir -p "$work"
    if [[ ! -f "$archive" ]] || ! echo "$archive_sum  $archive" | sha256sum -c --quiet; then
        curl -fsSL -o "$archive" "https://static.rust-lang.org/dist/rustc-$version-src.tar.xz"
        echo "$archive_sum  $archive" | sha256sum -c --quiet
    fi
    # Sources dépaquetées et corrigées à part, puis recopiées dans l'arbre
    # par `rsync --checksum` : un fichier inchangé garde sa date, et
    # `x.py` ne refait que ce que les fichiers changés touchent (le
    # compilateur n'est pas reconstruit pour un correctif de `library/`).
    # La construction précédente (build/) est gardée.
    fresh="$work/pose"
    rm -rf "$fresh" "$work/rustc-$version-src"
    tar -xJf "$archive" -C "$work"
    mv "$work/rustc-$version-src" "$fresh"
    # `patch` et non `git apply` : l'arbre est sous le dépôt de Pyrite, où
    # `git apply` sauterait sans rien dire les chemins hors du dossier
    # courant.
    for patch in toolchain/compilateur/*.patch; do
        patch -s -p1 -d "$fresh" <"$patch"
    done
    for patch in toolchain/patches/*.patch; do
        patch -s -p1 -d "$fresh/library" <"$patch"
    done
    # Les correctifs de `library/` désignent `silex-rt-std` depuis la copie
    # de la voie légère (target/library) ; ici, depuis l'arbre.
    relative="$(python3 -I -c 'import os, sys; print(os.path.relpath(sys.argv[1], sys.argv[2]))' \
        "$root/crates/silex-rt-std" "$tree/library/std")"
    sed -i "s|path = \"../../../crates/silex-rt-std\"|path = \"$relative\"|" "$fresh/library/std/Cargo.toml"
    mkdir -p "$tree"
    rsync -rlpc --delete --exclude=/build --exclude=/bootstrap.toml \
        --exclude=/.pyrite-empreinte "$fresh/" "$tree/"
    rm -rf "$fresh"
    sed "s|@RUNNER@|$root/scripts/silex-run.sh|" toolchain/bootstrap.toml >"$tree/bootstrap.toml"
    echo "$fingerprint" >"$tree/.pyrite-empreinte"
fi
# Le Cargo.lock de `library/` reçoit `silex-rt-std` et les crates de
# Basalte et d'Ardoise, toutes par chemin : rien n'est téléchargé. À chaque
# fois : la version de `silex-rt-std` suit celle de Pyrite. Depuis l'arbre :
# sa configuration de Cargo (.cargo/config.toml) sert les crates de
# crates.io depuis vendor/.
(cd "$tree" && RUSTC_BOOTSTRAP=1 cargo metadata --offline --format-version 1 \
    --manifest-path library/Cargo.toml >/dev/null)
[[ "${1:-}" == "--pose" ]] && exit 0

cd "$tree"
# Aucun chemin de la machine de construction dans les binaires : `x.py`
# renomme ses propres sources (`remap-debuginfo`) ; `silex-rt-std` et les
# crates de Basalte et d'Ardoise, hors de l'arbre, deviennent `/pyrite`,
# `/basalte` et `/ardoise` (pour les constructions de `x.py` après
# l'étape 0).
RUSTFLAGS_NOT_BOOTSTRAP="--remap-path-prefix=$root/crates=/pyrite/crates"
RUSTFLAGS_NOT_BOOTSTRAP+=" --remap-path-prefix=$root/target/basalte=/basalte"
RUSTFLAGS_NOT_BOOTSTRAP+=" --remap-path-prefix=$root/target/ardoise=/ardoise"
export RUSTFLAGS_NOT_BOOTSTRAP
python3 x.py build --stage 1 library -j "$jobs" \
    --target x86_64-unknown-linux-gnu,x86_64-unknown-silex
python3 x.py build --stage 1 cargo -j "$jobs"
stage="$tree/build/x86_64-unknown-linux-gnu/stage1"
cp "$tree/build/x86_64-unknown-linux-gnu/stage1-tools-bin/cargo" "$stage/bin/cargo"
rustup toolchain link pyrite "$stage"
rustup run pyrite rustc -vV
[[ "${1:-}" == "--essais" ]] || exit 0

# Ce qu'emploie le `runner` : Basalte et `ardoised` construits, le lanceur
# construit pour la cible.
(
    cd "$root"
    scripts/basalte.sh --build
    scripts/ardoise.sh --build
    scripts/std.sh exemples/lanceur
)
skips=(--test-args --exact)
while read -r skipped; do
    skips+=(--test-args --skip --test-args "$skipped")
done < <(awk '($1 == "std" || $1 == "stdtests") && $2 == "saute" { print $3 }' "$root/essais/exclusions.txt")
python3 x.py test --stage 1 library/std --target x86_64-unknown-silex --no-doc \
    -j "$jobs" --no-fail-fast "${skips[@]}"
