#!/usr/bin/env bash
# Lance un exécutable de la cible sous Silex et rend son code de sortie :
# le `runner` de Cargo pour x86_64-unknown-silex (posé par
# `scripts/std.sh <crate> --test`), utilisable seul.
#
# L'image de démarrage porte `ardoised` (service de fichiers d'Ardoise),
# `pyrite-lanceur` (exemples/lanceur), qu'`init` démarre, et l'exécutable
# sous le nom `test`. Le lanceur reçoit les arguments dans sa section
# `.pyrite_args` (écrite ici par `objcopy`), lance `test` avec eux en lui
# transmettant journal et fichiers (`+give`), recopie sa sortie au journal
# (débit accordé par le manifeste : `log:rate=8K`) et annonce son code. `pyrite-banc --relais run` rend
# ces lignes sur la sortie standard et finit avec ce code (101 si la
# machine n'a pas fini comme prévu).
#
# Variables : PYRITE_SANS_KVM=1 (émulation pure), PYRITE_SMP (cœurs,
# 1 par défaut), PYRITE_DELAI (secondes, 600 par défaut), PYRITE_MEMOIRE
# (Mio de la machine, défaut de `gres-banc` sinon), PYRITE_QUOTA (quota du
# lanceur, 160M par défaut), PYRITE_QUOTA_ENFANT (octets du programme
# essayé, pris sur celui du lanceur ; 128 Mio par défaut) et
# PYRITE_RESERVE (réserve du système, 200M par défaut). PYRITE_NOYAU :
# un noyau Basalte à démarrer à la place de celui que `xtask esp` vient de
# construire (le noyau lié par wild, par exemple). PYRITE_GARDER=1 : le
# dossier de travail (journal série `serie.log`) est gardé aussi en cas de
# réussite.
#
# Prérequis (posés par scripts/std.sh --test) : Basalte et `ardoised`
# construits, `pyrite-lanceur` construit pour la cible.
#
# Usage : scripts/silex-run.sh <exécutable> [arguments…]
set -euo pipefail
# Lancé par Cargo pendant `cargo test` pour la cible, directement
# (scripts/std.sh) ou sous `x.py test` (scripts/chaine.sh) : ses réglages
# de construction (dossier cible, drapeaux, compilateur, `library/`
# corrigée, bibliothèques de l'étape 1 dans LD_LIBRARY_PATH) ne valent pas
# pour le banc ni pour les commandes de Basalte, construites par la chaîne
# épinglée.
while read -r name; do
    case "$name" in
    CARGO_HOME) ;;
    CARGO_* | __CARGO_* | RUSTC* | RUSTDOC* | RUSTFLAGS* | RUSTUP_TOOLCHAIN | LD_LIBRARY_PATH) unset "$name" ;;
    esac
done < <(compgen -e)
root="$(cd "$(dirname "$0")/.." && pwd)"
elf="$(realpath "${1:?usage : scripts/silex-run.sh <exécutable> [arguments…]}")"
shift
# `x.py test` demande à libtest une sortie JSON (`-Z unstable-options
# --format json`), que libtest ne donne que si RUSTC_BOOTSTRAP est dans
# l'environnement du programme essayé : sous Silex, il n'y est pas, et le
# journal coupe les longues lignes. Ces options sont retirées ; `x.py`
# recopie la sortie ordinaire telle quelle et juge sur le code de sortie.
kept=()
while (($#)); do
    if [[ "$1" == -Z && "${2:-}" == unstable-options ]] || [[ "$1" == --format && "${2:-}" == json ]]; then
        shift 2
        continue
    fi
    kept+=("$1")
    shift
done
set -- "${kept[@]}"

launcher="$root/target/exemples/x86_64-unknown-silex/release/pyrite-lanceur"
ardoised="$root/target/ardoise-services/x86_64-unknown-none/release/ardoised"
for needed in "$launcher" "$ardoised" "$root/target/basalte/target/run/esp/EFI/BOOT/BOOTX64.EFI"; do
    [[ -f "$needed" ]] || {
        echo "silex-run : $needed manque (scripts/std.sh <crate> --test le construit)" >&2
        exit 101
    }
done

work="$root/target/essai/silex-run/$(basename "$elf")-${PYRITE_SANS_KVM:-0}-${PYRITE_SMP:-1}"
rm -rf "$work"
mkdir -p "$work/esp"

# Arguments : longueur sur 4 octets (petit-boutiste), puis séparés par un
# octet nul ; la section garde sa taille (4096 octets).
# Le quota du programme essayé, s'il est donné, passe en tête, sous une
# forme que le lanceur retire.
quota_args=()
[[ -n "${PYRITE_QUOTA_ENFANT:-}" ]] && quota_args=("pyrite-lanceur:quota=$PYRITE_QUOTA_ENFANT")
python3 -I - "$work/args.bin" "${quota_args[@]}" "$@" <<'PY'
import struct, sys
out, args = sys.argv[1], sys.argv[2:]
body = b"\0".join(a.encode() for a in args)
data = struct.pack("<I", len(body)) + body
if len(data) > 4096:
    sys.exit("silex-run : arguments de plus de 4092 octets")
open(out, "wb").write(data.ljust(4096, b"\0"))
PY
objcopy --update-section .pyrite_args="$work/args.bin" "$launcher" "$work/pyrite-lanceur"

# La chaîne sous Silex (PYRITE_TOOLCHAIN=1) : `pyrite-toolchaind` sert le
# volume target/chaine/toolchain.img (scripts/toolchain-image.sh), porté
# par sa section `.pyrite_volume`, en lecture seule, et le lanceur le
# monte sous `/toolchain` chez le programme essayé : `rustc` y est
# (`/toolchain/bin/rustc`).
toolchain_programs=()
toolchain_service=""
run_caps="endpoint:fs+give, log:rate=8K+give, boot-image"
run_after="fs"
if [[ "${PYRITE_TOOLCHAIN:-0}" == 1 ]]; then
    toolchaind="$root/target/pyrite-services/x86_64-unknown-none/release/pyrite-toolchaind"
    for needed in "$toolchaind" "$root/target/chaine/toolchain.img"; do
        [[ -f "$needed" ]] || {
            echo "silex-run : $needed manque (scripts/ardoise.sh --build, scripts/toolchain-image.sh)" >&2
            exit 101
        }
    done
    # Le volume voyage dans une section du service, que le chargeur ne
    # charge pas : l'image de démarrage n'accepte que des exécutables.
    objcopy --add-section .pyrite_volume="$root/target/chaine/toolchain.img" \
        --set-section-alignment .pyrite_volume=4096 \
        "$toolchaind" "$work/pyrite-toolchaind"
    toolchain_programs=(--program "pyrite-toolchaind=$work/pyrite-toolchaind")
    toolchain_service="
[toolchain]
source = boot:pyrite-toolchaind
caps = [receive+tag, boot-image, log]
quota = 16M
priority = service
restart = 5/30s
"
    run_caps="endpoint:fs+give, endpoint:toolchain+give, log:rate=8K+give, boot-image"
    run_after="fs, toolchain"
fi
# Le volume de travail (PYRITE_WORK=1, avec PYRITE_TOOLCHAIN=1) :
# `pyrite-workd`, 64 Mio en mémoire, monté par le lanceur sous `/work`.
if [[ "${PYRITE_WORK:-0}" == 1 ]]; then
    [[ "${PYRITE_TOOLCHAIN:-0}" == 1 ]] || {
        echo "silex-run : PYRITE_WORK demande PYRITE_TOOLCHAIN" >&2
        exit 101
    }
    workd="$root/target/pyrite-services/x86_64-unknown-none/release/pyrite-workd"
    [[ -f "$workd" ]] || {
        echo "silex-run : $workd manque (scripts/ardoise.sh --build)" >&2
        exit 101
    }
    toolchain_programs+=(--program "pyrite-workd=$workd")
    toolchain_service+="
[work]
source = boot:pyrite-workd
caps = [receive+tag, log]
quota = 112M
priority = service
restart = 5/30s
"
    run_caps="endpoint:fs+give, endpoint:toolchain+give, endpoint:work+give, log:rate=8K+give, boot-image"
    run_after="fs, toolchain, work"
fi
cat >"$work/run.silex" <<MANIFEST
# Exécuteur de Pyrite : \`pyrite-lanceur\` lance \`test\` (scripts/silex-run.sh).
[system]
reserve = ${PYRITE_RESERVE:-200M}

[fs]
source = boot:ardoised
caps = [receive+tag, log]
quota = 24M
priority = service
restart = 5/30s
$toolchain_service
[run]
source = boot:pyrite-lanceur
after = [$run_after]
caps = [$run_caps]
quota = ${PYRITE_QUOTA:-160M}
priority = service
restart = never
role = check
MANIFEST

(
    cd "$root/target/basalte"
    cargo xtask image --manifest "$work/run.silex" \
        --program "pyrite-lanceur=$work/pyrite-lanceur" \
        --program "test=$elf" \
        --program "ardoised=$ardoised" "${toolchain_programs[@]}" \
        --out "$work/boot.img"
    cargo xtask esp --loader target/run/esp/EFI/BOOT/BOOTX64.EFI \
        --image "$work/boot.img" --out "$work/esp"
    if [[ -n "${PYRITE_NOYAU:-}" ]]; then
        cp "$PYRITE_NOYAU" "$work/esp/silex/kernel.elf"
    fi
) >"$work/image.txt" 2>&1 || {
    cat "$work/image.txt" >&2
    exit 101
}

args=(--esp "$work/esp" --travail "$work" --sortie 33 --relais run
    --delai "${PYRITE_DELAI:-600}" --smp "${PYRITE_SMP:-1}"
    --attendu "run: pyrite-run: exit " --attendu "init: all checks passed")
# Sous émulation, un processeur dont `getrandom` croit le `RDRAND` : le
# `max` de QEMU se dit AMD de famille 6, que `getrandom` écarte.
args+=(--processeur-emule "max,la57=off,vendor=GenuineIntel")
[[ "${PYRITE_SANS_KVM:-0}" == 1 ]] && args+=(--sans-kvm)
[[ -n "${PYRITE_MEMOIRE:-}" ]] && args+=(--memoire "$PYRITE_MEMOIRE")
(cd "$root" && cargo build -q --locked -p pyrite-banc)
# Le dossier de travail (image, ESP, journal de la machine) n'est gardé
# qu'en cas d'échec : chaque exécutable d'essai en a un, et leurs noms
# changent à chaque construction.
code=0
"$root/target/debug/pyrite-banc" "${args[@]}" || code=$?
((code != 0)) || [[ -n "${PYRITE_GARDER:-}" ]] || rm -rf "$work"
exit "$code"
