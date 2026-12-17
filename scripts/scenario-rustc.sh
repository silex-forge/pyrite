#!/usr/bin/env bash
# Scénario `rustc-silex` : le `rustc` de la chaîne construit pour Silex
# (scripts/chaine.sh --rustc, Cranelift lié statiquement) démarré sous
# QEMU par l'exécuteur de Pyrite (scripts/silex-run.sh), trois fois :
#
# - `rustc -vV` : version de Pyrite, hôte x86_64-unknown-silex, version de
#   Cranelift (le moteur répond), sans révision git, aucune version de
#   LLVM ; code 0 ;
# - `rustc --print cfg` : la configuration de la cible, que le moteur
#   Cranelift calcule (`target_os="silex"`) ; code 0 ;
# - `rustc --crate-type lib /Bienvenue.txt` : le fichier lu par `std::fs` au
#   service d'Ardoise (`ardoised`), analysé, refusé avec le diagnostic
#   attendu (ligne, colonne, extrait) ; code 1.
#
# La machine a 768 Mio, le lanceur 480 Mio, `rustc` 384 Mio (l'exécutable
# fait 80 Mio, l'image de démarrage le porte).
#
# Usage : scripts/scenario-rustc.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."

rustc_silex="target/chaine/rustc-silex/bin/rustc"
[[ -x "$rustc_silex" ]] || {
    echo "scenario-rustc : $rustc_silex absent (scripts/chaine.sh --rustc)" >&2
    exit 2
}
mode="avec KVM"
if [[ "${1:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
export PYRITE_MEMOIRE=768 PYRITE_RESERVE=600M PYRITE_QUOTA=480M
export PYRITE_QUOTA_ENFANT=$((384 << 20)) PYRITE_DELAI=600

# run <code attendu> <arguments de rustc>… ; sur stdin, les lignes
# attendues, et celles qui ne doivent pas paraître précédées de `!`.
run() {
    local expected_code="$1" code=0 out line
    shift
    out="$(scripts/silex-run.sh "$rustc_silex" "$@" 2>&1)" || code=$?
    local failed=0
    if ((code != expected_code)); then
        echo "rustc $* : code $code, attendu $expected_code" >&2
        failed=1
    fi
    while IFS= read -r line; do
        if [[ "$line" == '!'* ]]; then
            ! grep -qF -- "${line#!}" <<<"$out" || {
                echo "rustc $* : ligne interdite : ${line#!}" >&2
                failed=1
            }
        elif ! grep -qF -- "$line" <<<"$out"; then
            echo "rustc $* : ligne absente : $line" >&2
            failed=1
        fi
    done
    if ((failed)); then
        echo "--- sortie" >&2
        echo "$out" >&2
        echo "ÉCHEC rustc-silex ($mode)" >&2
        exit 1
    fi
}

run 0 -vV <<'LINES'
rustc 1.96.0 (ac68faa20 2026-05-25) (Pyrite)
host: x86_64-unknown-silex
Cranelift version: 0.130.0
!Cranelift version: 0.130.0-
!LLVM version
LINES
run 0 --print cfg <<'LINES'
target_os="silex"
target_arch="x86_64"
target_has_atomic="64"
LINES
run 1 --crate-type lib /Bienvenue.txt <<'LINES'
error: expected one of `!` or `::`, found `dans`
 --> /Bienvenue.txt:1:11
1 | Bienvenue dans Silex.
LINES
echo "réussi rustc-silex ($mode)"
