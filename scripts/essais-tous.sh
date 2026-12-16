#!/usr/bin/env bash
# Lance scripts/essais.sh sur `exemples/essais-std`, sur les essais de la
# bibliothèque de Rust (`coretests`, `alloctests`, essais d'intégration de
# `std` : scripts/bibliotheque.sh) et sur chaque crate de
# essais/crates.txt, plusieurs crates à la fois (une machine QEMU par
# crate en cours), dans chaque configuration demandée l'une après l'autre
# pour une même crate. Les prérequis du `runner` (Basalte, `ardoised`, le
# lanceur) sont construits une fois avant.
#
# Configurations : `kvm` (1 cœur, avec KVM), `tcg` (1 cœur, sans KVM),
# `kvm-smp4` et `tcg-smp4` (4 cœurs). Par défaut : kvm tcg.
#
# Usage : scripts/essais-tous.sh [--jobs <n>] [configuration…]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire (chaque machine QEMU réserve 256 Mio).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
jobs=4
if [[ "${1:-}" == "--jobs" ]]; then
    jobs="${2:?--jobs demande un nombre}"
    shift 2
fi
configs=("$@")
((${#configs[@]})) || configs=(kvm tcg)
for config in "${configs[@]}"; do
    case "$config" in
    kvm | tcg | kvm-smp4 | tcg-smp4) ;;
    *)
        echo "essais-tous : configuration inconnue : $config" >&2
        exit 2
        ;;
    esac
done

mapfile -t crates < <(scripts/bibliotheque.sh && scripts/crates.sh)
scripts/basalte.sh --build
scripts/ardoise.sh --build
scripts/std.sh exemples/lanceur
export PYRITE_PREREQUIS_PRETS=1

logs="$root/target/essais/tous"
rm -rf "$logs"
mkdir -p "$logs"

# Une crate, toutes les configurations ; son journal sous target/essais/tous.
one() {
    local crate="$1" log options
    log="$logs/$(basename "$crate").txt"
    shift
    for config in "$@"; do
        options=()
        [[ "$config" == tcg* ]] && options+=(--sans-kvm)
        [[ "$config" == *-smp4 ]] && options+=(--smp 4)
        scripts/essais.sh "$crate" "${options[@]}" >>"$log" 2>&1 || {
            echo "== $crate ($config) : échec, journal $log" >&2
            tail -40 "$log" >&2
            return 1
        }
        tail -1 "$log"
    done
}
export -f one
export logs

printf '%s\n' exemples/essais-std "${crates[@]}" |
    xargs -P "$jobs" -I{} bash -c 'one "$@"' _ {} "${configs[@]}"
