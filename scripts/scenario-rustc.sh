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
#   attendu (ligne, colonne, extrait) ; code 1 ;
#
# puis la compilation sous Silex (`exemples/compilation`, lancé par
# l'exécuteur avec la chaîne : PYRITE_TOOLCHAIN=1) : la `std` de la cible
# lue sous `/toolchain` (service `pyrite-toolchaind`, lecture seule,
# écriture refusée), `/bonjour.rs` écrit sur le volume d'Ardoise,
# `/toolchain/bin/rustc` lancé par `std::process::Command` (l'exécutable lu
# au service de la chaîne), qui le compile et le lie par
# `/toolchain/bin/wild` (lancé par `rustc`) en `/bonjour` (ELF indépendant
# de la position, x86-64) ; `/bonjour`, lancé par `std::process::Command`,
# écrit `bonjour` ; puis une macro procédurale maison (édition 2021)
# compilée sous Silex en exécutable de macros, et une crate (édition 2024)
# qui la dérive : `/derive` écrit `bonjour de Silex, champ salut`, ce
# que la macro voit des fichiers (rien : elle tourne sans aucune capacité
# de `rustc`) et ce qu'une macro qui écrit sur sa sortie standard a lu
# (rien, le pont intact) ; une crate dont une macro panique et une autre
# boucle (tuée à l'échéance, 30 s) : `rustc` rapporte les deux et finit
# avec 1 ; enfin une crate avec `asm!` et `global_asm!`, assemblés par
# `/toolchain/bin/silex-as`, compilée et lancée.
#
# Les trois premières machines ont 768 Mio, le lanceur 480 Mio, `rustc`
# 384 Mio (l'exécutable fait 80 Mio, l'image de démarrage le porte) ; la
# compilation 1,5 Gio, `rustc` 640 Mio, `wild` 128 Mio.
#
# Usage : scripts/scenario-rustc.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/commun.sh
# Sortie des étapes de préparation, gardée pour la dire en cas d'échec.
prep=target/essai/scenario-rustc-preparation.txt
mkdir -p target/essai
: >"$prep"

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
# attendues, et celles qui ne doivent pas paraître précédées de `!`. Le
# programme essayé est `$program` (rustc par défaut).
program="$rustc_silex"
run() {
    local expected_code="$1" code=0 out line
    shift
    out="$(scripts/silex-run.sh "$program" "$@" 2>&1)" || code=$?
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
    grep -F 'measure:' <<<"$out" || true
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

preparer "$prep" scripts/std.sh exemples/lanceur
preparer "$prep" scripts/std.sh exemples/compilation
scripts/toolchain-image.sh >/dev/null
program="target/exemples/x86_64-unknown-silex/release/std-compilation"
# Cinq compilations (bonjour, la macro, la crate qui la dérive, celle
# dont les macros paniquent et bouclent, l'assembleur) : près de 25 min
# sans KVM.
export PYRITE_TOOLCHAIN=1 PYRITE_MEMOIRE=1536 PYRITE_RESERVE=1200M PYRITE_QUOTA=900M
export PYRITE_DELAI=2700
export PYRITE_QUOTA_ENFANT=$((800 << 20))
run 0 $((640 << 20)) <<'LINES'
toolchain: libstd found, read-only
source: /bonjour.rs written
rustc: exit 0
executable: /bonjour, ELF position-independent x86-64,
run: /bonjour said "bonjour"
run: /bonjour exit 0
executable: /libbonjour_derive.so, ELF position-independent x86-64,
run: /derive said "bonjour de Silex, champ salut"
run: /derive said "fichiers: source Unsupported, absent Unsupported, chaine Unsupported"
run: /derive said "bavarde: 0 octets lus"
run: /derive exit 0
macro panic: reported by rustc, exit 1
macro loop: killed at the deadline, reported by rustc
run: /asm said "asm: 16 10 14 21 42 0x78563412"
run: /asm exit 0
measure: reading toolchain took
bye
!FAILED
LINES
echo "réussi rustc-silex ($mode)"
