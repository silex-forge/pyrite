#!/usr/bin/env bash
# Pose sous target/bibliotheque les essais de la bibliothèque de Rust,
# pris tels quels dans les sources `library/` de la chaîne épinglée
# (composant `rust-src`) :
#   - `coretests` (essais de `core`) et `alloctests` (essais de `alloc`),
#     que Pyrite ne corrige pas : chacun devient une crate hors de tout
#     espace de travail (`[workspace]` ajouté) ; `alloc` est un lien vers
#     les sources de la chaîne, `alloctests` en compile des modules
#     (`#[path = "../alloc/…"]`) ;
#   - `stdtests` : les essais d'intégration de `std` (copie de
#     `library/std/tests`), dans une crate dont le manifeste reprend les
#     cibles d'essai de celui de `std`. Une seule retouche :
#     `tests/sync/lib.rs` emploie `std::sync::poison` sans déclarer
#     `#![feature(sync_poison_mod)]` (construit hors de `x.py`, il ne
#     compile pas sans elle) ; la ligne lui est ajoutée. Les essais unitaires de `std`
#     (`src/**/tests.rs`) demandent de construire `std` elle-même comme
#     crate d'essai à côté de la `std` de la cible : hors de portée de la
#     voie légère (conception, 9.5).
# Leurs dépendances d'essai (`rand`, `rand_xorshift`) viennent de
# crates.io, aux versions du Cargo.lock de `library/`.
#
# Ces crates emploient des fonctionnalités instables : scripts/essais.sh
# les construit sur l'hôte avec RUSTC_BOOTSTRAP=1, comme la `std` de la
# cible.
#
# Usage : scripts/bibliotheque.sh   (écrit les dossiers des deux crates)
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
source="$(rustc --print sysroot)/lib/rustlib/src/rust/library"
[[ -d "$source/coretests" && -d "$source/alloctests" ]] || {
    echo "bibliotheque : coretests ou alloctests absents de rust-src" >&2
    exit 1
}
out="$root/target/bibliotheque"
stamp="$(rustc -V) $(sha256sum "$0" | cut -c1-16)"
if [[ ! -f "$out/.pyrite-posee" || "$(cat "$out/.pyrite-posee")" != "$stamp" ]]; then
    rm -rf "$out"
    mkdir -p "$out"
    ln -s "$source/alloc" "$out/alloc"
    for crate in coretests alloctests; do
        cp -r "$source/$crate" "$out/$crate"
        chmod -R u+w "$out/$crate"
        printf '\n# Ajouté par Pyrite : hors de tout espace de travail.\n[workspace]\n' \
            >>"$out/$crate/Cargo.toml"
        # Les versions de `library/` pour les dépendances d'essai.
        cp "$source/Cargo.lock" "$out/$crate/Cargo.lock"
    done
    mkdir -p "$out/stdtests"
    cp -r "$source/std/tests" "$out/stdtests/tests"
    chmod -R u+w "$out/stdtests/tests"
    sed -i '1i #![feature(sync_poison_mod)] // Ajouté par Pyrite (scripts/bibliotheque.sh).' \
        "$out/stdtests/tests/sync/lib.rs"
    touch "$out/stdtests/lib.rs"
    cp "$source/Cargo.lock" "$out/stdtests/Cargo.lock"
    {
        echo "# Écrit par scripts/bibliotheque.sh : essais d'intégration de std."
        printf '[package]\nname = "stdtests"\nversion = "0.0.0"\nedition = "2024"\n'
        printf 'license = "MIT OR Apache-2.0"\npublish = false\n\n'
        printf '[lib]\npath = "lib.rs"\ntest = false\ndoc = false\n\n'
        # Dépendances d'essai et cibles d'essai déclarées de `std`.
        sed -n '/^\[dev-dependencies\]/,/^$/p' "$source/std/Cargo.toml"
        awk '/^\[\[test\]\]/ { on = 1 } /^\[\[bench\]\]/ || /^\[lints/ || /^\[package\./ { on = 0 } on' \
            "$source/std/Cargo.toml"
        printf '\n[workspace]\n'
    } >"$out/stdtests/Cargo.toml"
    echo "$stamp" >"$out/.pyrite-posee"
fi
echo "target/bibliotheque/coretests"
echo "target/bibliotheque/alloctests"
echo "target/bibliotheque/stdtests"
