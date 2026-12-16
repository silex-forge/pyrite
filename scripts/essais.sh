#!/usr/bin/env bash
# Lance les essais Rust d'une crate (`cargo test --release --tests`) sur
# l'hôte puis sous Silex (scripts/std.sh <crate> --test, une machine QEMU
# par exécutable d'essai), et compare les deux listes : même nom, même
# issue (`ok`, `ignored`, `FAILED`) pour chaque essai, mêmes comptes. Les
# deux exécutions doivent réussir.
#
# Usage : scripts/essais.sh <dossier de la crate> [--sans-kvm]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
crate="${1:?usage : scripts/essais.sh <dossier de la crate> [--sans-kvm]}"
mode="avec KVM"
if [[ "${2:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
name="$(basename "$crate")"
work="$root/target/essais/$name"
mkdir -p "$work"

# Les lignes qui disent l'issue de chaque essai et les comptes, sans les
# durées, triées : l'ordre des essais n'est pas fixé.
outcomes() {
    grep -aE '^(test .* \.\.\. |test result: |running [0-9]+ tests?$)' "$1" |
        sed -E 's/; finished in .*$//' | sort
}

CARGO_TARGET_DIR="$root/target/essais-hote" \
    cargo test --release --tests --manifest-path "$crate/Cargo.toml" >"$work/hote.txt" 2>&1 || {
    tail -30 "$work/hote.txt" >&2
    echo "essais $name : échec sur l'hôte" >&2
    exit 1
}
scripts/std.sh "$crate" --test --tests >"$work/silex.txt" 2>&1 || {
    grep -avE '^\s+(Compiling|Updating|Downloaded|Downloading|Finished)' "$work/silex.txt" | tail -40 >&2
    echo "essais $name : échec sous Silex ($mode)" >&2
    exit 1
}
outcomes "$work/hote.txt" >"$work/hote.issues"
outcomes "$work/silex.txt" >"$work/silex.issues"
if ! diff -u "$work/hote.issues" "$work/silex.issues" >"$work/ecarts.diff"; then
    cat "$work/ecarts.diff" >&2
    echo "essais $name : l'hôte et Silex diffèrent ($mode)" >&2
    exit 1
fi
count="$(grep -c ' \.\.\. ' "$work/silex.issues" || true)"
echo "essais $name : $count essais, mêmes issues sur l'hôte et sous Silex ($mode)"
