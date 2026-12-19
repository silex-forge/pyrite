#!/usr/bin/env bash
# Scénario `kernel-on-silex` (jalon 5.6) : sous Silex,
# `exemples/noyau-entier` fait construire par `/toolchain/bin/sbuild` le
# noyau Basalte entier (`basalte-kernel` et ses dépendances, son script de
# construction compris) pour `x86_64-unknown-none`, dans la copie de
# l'espace de travail de Basalte (`/toolchain/essais/basalte-complet`),
# sans plan de l'hôte ; `/toolchain/bin/rustc` compile (Cranelift,
# `global_asm!` par `silex-as`) et `/toolchain/bin/wild` lie selon le
# `linker.ld` du noyau (PHDRS, `--orphan-handling=error`).
#
# Le programme recopie le noyau au journal (base64, lignes numérotées) ;
# l'hôte le reconstitue sous target/essai/noyau-entier/, vérifie qu'aucune
# ligne ne manque, que l'entrée et les trois segments (texte R-X, données
# constantes R--, données RW-, à 0xffffffff80000000 et après) sont ceux
# du script, puis le démarre à la place du noyau de `xtask`
# (scripts/silex-run.sh, PYRITE_NOYAU) : `init: all checks passed`, et
# `std-enfant quick` finit avec 0.
#
# Durées : construction 27 min avec KVM, 3 h sans, recopie 9 min ; deux
# fois plus sur une machine chargée (délai : 2 h et 12 h, garde contre un
# blocage).
#
# La machine a 5 Gio ; `sbuild` 3400 Mio, chaque `rustc` 2400 Mio (une
# unité à la fois), `wild` 600 Mio.
#
# Usage : scripts/scenario-noyau-entier.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/commun.sh
# Sortie des étapes de préparation, gardée pour la dire en cas d'échec.
prep=target/essai/scenario-noyau-entier-preparation.txt
mkdir -p target/essai
: >"$prep"

mode="avec KVM"
if [[ "${1:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
preparer "$prep" scripts/ardoise.sh --build
preparer "$prep" scripts/std.sh exemples/lanceur
preparer "$prep" scripts/std.sh exemples/enfant
preparer "$prep" scripts/std.sh exemples/noyau-entier
preparer "$prep" scripts/toolchain-image.sh

work=target/essai/noyau-entier
rm -rf "$work"
mkdir -p "$work"
fail() {
    echo "kernel-on-silex : $*" >&2
    echo "ÉCHEC kernel-on-silex ($mode)" >&2
    exit 1
}

sbuild_mio=3400
job_mio=2400
code=0
(
    export PYRITE_TOOLCHAIN=1 PYRITE_WORK=1 PYRITE_MEMOIRE=5120
    export PYRITE_RESERVE=$((sbuild_mio + 600))M PYRITE_QUOTA=$((sbuild_mio + 300))M
    export PYRITE_QUOTA_ENFANT=$(((sbuild_mio + 200) << 20))
    if [[ -n "${PYRITE_SANS_KVM:-}" ]]; then
        export PYRITE_DELAI=43200
    else
        export PYRITE_DELAI=7200
    fi
    scripts/silex-run.sh target/exemples/x86_64-unknown-silex/release/std-noyau-entier \
        $((sbuild_mio << 20)) $((job_mio << 20)) $((600 << 20))
) >"$work/sortie.txt" 2>&1 || code=$?
out="$work/sortie.txt"
grep -E '^(sbuild: Jobs|sbuild build:|kernel: (entry|load|[0-9]+ bytes|end)|measure:)' "$out" || true
if ((code != 0)); then
    # Tout, sauf les lignes du noyau recopié et les avertissements répétés
    # de `soft-float` : le message de l'éditeur de liens en entier.
    grep -v '^k[0-9]\{5\} ' "$out" | grep -v "soft-float\|warning: 1 warning emitted\|^sbuild:   |$\|^$" | tail -200 >&2
    fail "code $code, attendu 0"
fi
for line in "sbuild build: exit 0" "kernel: end " "bye"; do
    grep -qF -- "$line" "$out" || fail "ligne absente : $line"
done
! grep -qF "no quota left" "$out" || fail "quota épuisé"

# Le noyau, reconstitué : chaque ligne une fois, dans l'ordre, la taille
# annoncée.
elf="$work/basalte-kernel"
python3 - "$out" "$elf" <<'PY' || fail "noyau mal recopié"
import base64, re, sys
text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
size = int(re.search(r"kernel: (\d+) bytes", text).group(1))
count = int(re.search(r"kernel: end (\d+)", text).group(1))
lines = re.findall(r"^k(\d{5}) (\S+)$", text, re.M)
numbers = [int(n) for n, _ in lines]
if numbers != list(range(count)):
    sys.exit(f"lignes {len(numbers)} sur {count}, ou dans le désordre")
data = b"".join(base64.b64decode(chunk, validate=True) for _, chunk in lines)
if len(data) != size:
    sys.exit(f"{len(data)} octets, annoncés {size}")
open(sys.argv[2], "wb").write(data)
PY

# L'entrée et les segments que veut le script du noyau.
python3 - "$elf" <<'PY' || fail "segments inattendus"
import struct, sys
elf = open(sys.argv[1], "rb").read()
assert elf[:5] == b"\x7fELF\x02" and struct.unpack_from("<H", elf, 0x10)[0] == 2, "pas un ELF64 exécutable"
entry, phoff = struct.unpack_from("<QQ", elf, 0x18)
size, count = struct.unpack_from("<HH", elf, 0x36)
loads = []
for n in range(count):
    p_type, flags, _, vaddr, _, filesz, memsz = struct.unpack_from("<IIQQQQQ", elf, phoff + n * size)
    if p_type == 1:
        loads.append((vaddr, filesz, memsz, flags))
assert [l[3] for l in loads] == [5, 4, 6], f"droits {[l[3] for l in loads]}"
assert loads[0][0] == 0xFFFFFFFF80000000, f"texte à {loads[0][0]:#x}"
for (a, fa, ma, _), (b, _, _, _) in zip(loads, loads[1:]):
    assert a + ma <= b and b % 4096 == 0, f"segments {a:#x}+{ma:#x}, {b:#x}"
text = loads[0]
assert text[0] <= entry < text[0] + text[1], f"entrée {entry:#x} hors du texte"
print(f"kernel-on-silex : entrée {entry:#x}, segments " +
      ", ".join(f"{v:#x} {f:#x}/{m:#x}" for v, f, m, _ in loads))
PY

# Le noyau construit sous Silex démarre et passe les contrôles d'`init`.
boot="$work/demarrage.txt"
PYRITE_NOYAU="$PWD/$elf" scripts/silex-run.sh \
    target/exemples/x86_64-unknown-silex/release/std-enfant quick >"$boot" 2>&1 ||
    { cat "$boot" >&2; fail "le noyau construit sous Silex n'a pas démarré"; }
grep -qx "quick" "$boot" || { cat "$boot" >&2; fail "std-enfant quick absent"; }
echo "réussi kernel-on-silex ($mode)"
