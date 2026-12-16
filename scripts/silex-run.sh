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
# au débit du noyau et annonce son code. `pyrite-banc --relais run` rend
# ces lignes sur la sortie standard et finit avec ce code (101 si la
# machine n'a pas fini comme prévu).
#
# Variables : PYRITE_SANS_KVM=1 (émulation pure), PYRITE_SMP (cœurs,
# 1 par défaut), PYRITE_DELAI (secondes, 600 par défaut).
#
# Prérequis (posés par scripts/std.sh --test) : Basalte et `ardoised`
# construits, `pyrite-lanceur` construit pour la cible.
#
# Usage : scripts/silex-run.sh <exécutable> [arguments…]
set -euo pipefail
# Lancé par Cargo pendant `cargo test` pour la cible : ses réglages de
# construction (dossier cible, drapeaux, `library/` corrigée) ne valent pas
# pour le banc ni pour les commandes de Basalte.
unset CARGO_TARGET_DIR CARGO_ENCODED_RUSTFLAGS RUSTFLAGS RUSTC_BOOTSTRAP \
    __CARGO_TESTS_ONLY_SRC_ROOT CARGO_TARGET_X86_64_UNKNOWN_SILEX_RUNNER
root="$(cd "$(dirname "$0")/.." && pwd)"
elf="$(realpath "${1:?usage : scripts/silex-run.sh <exécutable> [arguments…]}")"
shift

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
python3 -I - "$work/args.bin" "$@" <<'PY'
import struct, sys
out, args = sys.argv[1], sys.argv[2:]
body = b"\0".join(a.encode() for a in args)
data = struct.pack("<I", len(body)) + body
if len(data) > 4096:
    sys.exit("silex-run : arguments de plus de 4092 octets")
open(out, "wb").write(data.ljust(4096, b"\0"))
PY
objcopy --update-section .pyrite_args="$work/args.bin" "$launcher" "$work/pyrite-lanceur"

cat >"$work/run.silex" <<'MANIFEST'
# Exécuteur de Pyrite : `pyrite-lanceur` lance `test` (scripts/silex-run.sh).
[system]
reserve = 200M

[fs]
source = boot:ardoised
caps = [receive, log]
quota = 24M
priority = service
restart = 5/30s

[run]
source = boot:pyrite-lanceur
after = [fs]
caps = [endpoint:fs+give, log+give, boot-image]
quota = 160M
priority = service
restart = never
role = check
MANIFEST

(
    cd "$root/target/basalte"
    cargo xtask image --manifest "$work/run.silex" \
        --program "pyrite-lanceur=$work/pyrite-lanceur" \
        --program "test=$elf" \
        --program "ardoised=$ardoised" \
        --out "$work/boot.img"
    cargo xtask esp --loader target/run/esp/EFI/BOOT/BOOTX64.EFI \
        --image "$work/boot.img" --out "$work/esp"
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
(cd "$root" && cargo build -q --locked -p pyrite-banc)
exec "$root/target/debug/pyrite-banc" "${args[@]}"
