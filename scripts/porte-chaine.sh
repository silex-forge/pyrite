#!/usr/bin/env bash
# Porte de la chaîne de Pyrite (jalon 5.1), à passer avec la porte
# ordinaire (scripts/porte.sh) avant chaque version qui touche la chaîne.
# Locale seulement : la construction de la chaîne (LLVM, rustc) dépasse ce
# qu'offre la CI ; la CI garde la voie légère.
#
# 1. chaîne construite ou à jour (scripts/chaine.sh --rustc), liée à rustup
#    sous le nom `pyrite`, et `rustc` construit pour Silex ;
# 2. la cible intégrée au compilateur donne la même spécification que
#    toolchain/x86_64-unknown-silex.attendu.json (scripts/cible.sh) ;
# 3. exemples construits par la chaîne **sans RUSTC_BOOTSTRAP** ni
#    `-Zbuild-std` (`cargo +pyrite build --target x86_64-unknown-silex`),
#    mêmes vérifications des exécutables que la porte ordinaire
#    (scripts/conformes.sh) ;
# 4. les scénarios QEMU de la porte ordinaire, avec KVM et sans KVM ;
# 5. essais Rust sous Silex des crates de essais/crates.txt et de la
#    bibliothèque de Rust, comme la porte ordinaire, avec KVM ;
# 6. essais unitaires de `std` et essais de std/tests par `x.py test`
#    (scripts/chaine.sh --essais), avec KVM ;
# 7. `rustc` sous Silex : exécutable statique sans chemin de la machine ni
#    symbole de LLVM ni segment inscriptible et exécutable,
#    scénario rustc-silex (scripts/scenario-rustc.sh) avec KVM et sans KVM ;
#    scénario kernel-crate-on-silex (scripts/scenario-noyau.sh), de même ;
#    scénario sbuild-build (scripts/scenario-scripts.sh), de même ;
#    scénario kernel-tests-on-silex (scripts/scenario-essais-noyau.sh), de même ;
#    scénario kernel-on-silex (scripts/scenario-noyau-entier.sh), de même :
#    le noyau entier construit et lié sous Silex, puis démarré ; et avec
#    KVM sur 4 cœurs (`--smp 4`) : construit et démarré sur 4 cœurs.
#
# Usage : scripts/porte-chaine.sh
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

# Un programme d'utilisateur ne demande rien d'instable à la chaîne.
unset RUSTC_BOOTSTRAP
export PYRITE_CHAINE=1

step "chaîne"
started="$(date +%s)"
scripts/chaine.sh --rustc
echo "chaîne : $(($(date +%s) - started)) s"

step "cible intégrée"
scripts/cible.sh

step "exemples construits par la chaîne"
for example in exemples/*/ toolchain/silex-as toolchain/sbuild; do
    scripts/std.sh "$example"
done
scripts/conformes.sh

for scenario in std-hello std-panique std-fs std-fils std-pile std-unwind std-process std-process-relais; do
    step "scénario $scenario (chaîne)"
    scripts/scenario.sh "$scenario"
    scripts/scenario.sh "$scenario" --sans-kvm
done
step "scénario std-fils sur 4 cœurs (chaîne)"
scripts/scenario.sh std-fils --smp 4

step "essais Rust sous Silex (chaîne)"
started="$(date +%s)"
scripts/essais-tous.sh --jobs 4 kvm
echo "essais Rust sous Silex : $(($(date +%s) - started)) s"

step "essais de std par x.py (chaîne)"
started="$(date +%s)"
scripts/chaine.sh --essais
echo "essais de std par x.py : $(($(date +%s) - started)) s"

step "rustc sous Silex"
rustc_silex=target/chaine/rustc-silex/bin/rustc
LC_ALL=C readelf -h "$rustc_silex" | grep -q 'Type:.*DYN' || {
    echo "rustc pour Silex : pas un exécutable indépendant de sa position" >&2
    exit 1
}
if LC_ALL=C readelf -lW "$rustc_silex" | grep -q INTERP || LC_ALL=C readelf -dW "$rustc_silex" | grep -q NEEDED; then
    echo "rustc pour Silex : lié dynamiquement" >&2
    exit 1
fi
# W^X : aucun segment inscriptible et exécutable (le chargeur de Basalte
# le refuse depuis 0.28.0).
if LC_ALL=C readelf -lW "$rustc_silex" | awk '$1 == "LOAD" && $(NF - 1) ~ /W/ && $(NF - 1) ~ /E/' | grep -q .; then
    echo "rustc pour Silex : segment inscriptible et exécutable" >&2
    exit 1
fi
# Aucun symbole de LLVM (fonctions C `LLVM…`, C++ `llvm::`) : Cranelift seul.
if nm target/chaine/rustc-silex/rustc-symboles | grep -qE ' LLVM[A-Z]|_ZN4llvm'; then
    echo "rustc pour Silex : LLVM lié" >&2
    exit 1
fi
if strings -a "$rustc_silex" | grep -qF "$PWD"; then
    echo "rustc pour Silex : chemin de la machine de construction" >&2
    exit 1
fi
ls -l "$rustc_silex"
scripts/scenario-rustc.sh
scripts/scenario-rustc.sh --sans-kvm

step "noyau construit sous Silex (kernel-crate-on-silex)"
scripts/scenario-noyau.sh
scripts/scenario-noyau.sh --sans-kvm

step "scripts de construction sous Silex (sbuild-build)"
scripts/scenario-scripts.sh
scripts/scenario-scripts.sh --sans-kvm

step "essais du noyau sous Silex (kernel-tests-on-silex)"
scripts/scenario-essais-noyau.sh
scripts/scenario-essais-noyau.sh --sans-kvm

step "noyau entier construit sous Silex et démarré (kernel-on-silex)"
scripts/scenario-noyau-entier.sh
scripts/scenario-noyau-entier.sh --sans-kvm
scripts/scenario-noyau-entier.sh --smp 4

printf '\nporte de la chaîne verte\n'
