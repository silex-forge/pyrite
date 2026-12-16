#!/usr/bin/env bash
# Porte de qualité de Pyrite, à passer en entier avant chaque version.
#
# 1. format (espace de travail de l'hôte et programmes d'exemple) ;
# 2. clippy de l'hôte, avertissements refusés ;
# 3. essais de l'hôte, puis sous Miri (nightly épinglée, seule étape qui
#    l'emploie) ;
# 4. clippy de `silex-rt-std` pour la cible (son module `sys`, qui parle au
#    noyau, ne se compile que là) ;
# 5. documentation de `silex-rt-std` sans lien cassé (hôte et cible), et
#    essai de la spécification de la cible (scripts/cible.sh) ;
# 6. `std` et exemples construits pour la cible ; les exécutables sont
#    statiques, indépendants de la position, sans symbole indéfini (ni
#    `libc` ni C), sans `PT_INTERP`, avec un `PT_TLS` (variables locales
#    des fils, que le chargeur de Basalte accepte depuis 0.11.0) et leurs
#    en-têtes de programme dans le premier segment (`std` y lit le modèle
#    du bloc de chaque fil) ;
# 7. scénarios QEMU `std-hello`, `std-panique`, `std-fs`, `std-fils` (1 et
#    4 cœurs), `std-pile`, `std-unwind`, `std-process` et
#    `std-process-relais` (qui lancent `std-enfant`), avec KVM (s'il est là) et sans KVM, jugés par
#    `pyrite-banc` sur le banc commun `gres-banc` ;
# 8. essais Rust sous Silex (jalon 4.5) : `cargo test` de `exemples/
#    essais-std`, de `coretests`, `alloctests` et des essais d'intégration
#    de `std` (scripts/bibliotheque.sh), et des crates ordinaires de
#    essais/crates.txt, lancé sur l'hôte puis sous Silex
#    (`scripts/silex-run.sh`, le `runner` de Cargo), avec KVM sur 1 et 4
#    cœurs et sans KVM, quatre machines QEMU à la fois
#    (scripts/essais-tous.sh), mêmes issues essai par essai hors écarts
#    écrits (essais/exclusions.txt) ; un essai qui échoue exprès
#    (`--ignored`) rend 101 et `FAILED` ;
# 9. dossiers de construction sous 10 Gio.
#
# Usage : scripts/porte.sh
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
MIRI_NIGHTLY="${PYRITE_MIRI_NIGHTLY:-nightly-2026-12-06}"
step() { printf '\n== %s\n' "$*"; }

step "format"
cargo fmt --all --check
for example in exemples/*/; do
    cargo fmt --manifest-path "$example/Cargo.toml" --check
done

# `silex-rt-std` prend `basalte-sys` dans la copie épinglée de Basalte et
# `ardoise-proto` dans celle d'Ardoise.
scripts/basalte.sh
scripts/ardoise.sh

step "clippy (hôte)"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "essais (hôte)"
cargo test --workspace --locked

step "essais sous Miri ($MIRI_NIGHTLY)"
cargo "+$MIRI_NIGHTLY" miri test --workspace --locked

step "clippy (cible x86_64-unknown-silex)"
RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$root/target/clippy-silex" \
    cargo clippy -p silex-rt-std --no-deps --locked \
    --target toolchain/x86_64-unknown-silex.json \
    -Zbuild-std=core,alloc -Zjson-target-spec -- -D warnings

step "documentation de silex-rt-std (hôte et cible), avertissements refusés"
RUSTDOCFLAGS="-D warnings" cargo doc -p silex-rt-std --no-deps --locked -q
RUSTDOCFLAGS="-D warnings" RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$root/target/clippy-silex" \
    cargo doc -p silex-rt-std --no-deps --locked -q \
    --target toolchain/x86_64-unknown-silex.json \
    -Zbuild-std=core,alloc -Zjson-target-spec

step "cible"
scripts/cible.sh

step "std et exemples pour la cible"
for example in exemples/*/; do
    scripts/std.sh "$example"
done
for elf in target/exemples/x86_64-unknown-silex/release/{std-{hello,panique,fs,fils,pile,unwind,process,enfant},pyrite-lanceur}; do
    header="$(readelf -hW "$elf")"
    segments="$(readelf -lW "$elf")"
    undefined="$(readelf -sW "$elf" | awk '$7 == "UND" && $8 != ""')"
    grep -q 'DYN (' <<<"$header" || {
        echo "$elf : pas un exécutable indépendant de la position" >&2
        exit 1
    }
    if grep -q 'INTERP' <<<"$segments"; then
        echo "$elf : segment PT_INTERP" >&2
        exit 1
    fi
    grep -q '^ *TLS ' <<<"$segments" || {
        echo "$elf : pas de segment PT_TLS" >&2
        exit 1
    }
    # `PHDR` dans le premier `LOAD`, à l'adresse 0 : `std` lit les en-têtes
    # de programme à `__ehdr_start`.
    awk '$1 == "LOAD" { print $3; exit }' <<<"$segments" | grep -qx '0x0000000000000000' || {
        echo "$elf : premier segment pas à l'adresse 0" >&2
        exit 1
    }
    if [[ -n "$undefined" ]]; then
        echo "$elf : symboles indéfinis :" >&2
        echo "$undefined" >&2
        exit 1
    fi
    if strings "$elf" | grep -q "$HOME"; then
        echo "$elf : contient un chemin de la machine de construction" >&2
        exit 1
    fi
    echo "$elf : $(stat -c %s "$elf") octets, conforme"
done

for scenario in std-hello std-panique std-fs std-fils std-pile std-unwind std-process std-process-relais; do
    step "scénario $scenario"
    scripts/scenario.sh "$scenario"
    scripts/scenario.sh "$scenario" --sans-kvm
done
step "scénario std-fils sur 4 cœurs"
scripts/scenario.sh std-fils --smp 4
scripts/scenario.sh std-fils --smp 4 --sans-kvm

step "essais Rust sous Silex"
started="$(date +%s)"
scripts/essais-tous.sh --jobs 4 kvm tcg kvm-smp4
echo "essais Rust sous Silex : $(($(date +%s) - started)) s"
# Un échec se voit : l'essai `fails_on_purpose` (ignoré d'ordinaire).
if scripts/std.sh exemples/essais-std --test --tests -- --ignored >target/essais/echec.txt 2>&1; then
    echo "un essai en échec sous Silex n'a pas fait échouer cargo test" >&2
    exit 1
fi
grep -q '^test tests::fails_on_purpose ... FAILED' target/essais/echec.txt || {
    echo "l'échec voulu n'est pas rapporté" >&2
    exit 1
}
echo "échec voulu : rapporté, cargo test en échec"

step "taille des dossiers de construction"
used="$(du -sk target | cut -f1)"
echo "target : $((used / 1024)) Mio"
((used < 10 * 1024 * 1024)) || {
    echo "target dépasse 10 Gio" >&2
    exit 1
}

printf '\nporte verte\n'
