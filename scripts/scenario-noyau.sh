#!/usr/bin/env bash
# Scénario `kernel-crate-on-silex` (jalon 5.4) : sous Silex,
# `exemples/noyau` lance `/toolchain/bin/sbuild`, qui construit pour
# `x86_64-unknown-none` `basalte-frame-alloc` et `basalte-cap` avec leurs
# dépendances de l'espace de travail de Basalte (douze bibliothèques,
# sources lues sous `/toolchain/essais/basalte`, `core` et `alloc` sous
# `/toolchain/lib/rustlib/x86_64-unknown-none`) par
# `/toolchain/bin/rustc` ; chaque `.rlib` est identique à l'octet à celle
# que le `rustc` de l'hôte avec Cranelift (target/chaine/rustc-hote) a
# faite (scripts/toolchain-image.sh) ; une seconde passe ne refait rien.
#
# La machine a 1,5 Gio, le lanceur 1,1 Gio, le programme 1000 Mio, `sbuild` 880 Mio, chaque
# `rustc` 640 Mio.
#
# Usage : scripts/scenario-noyau.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/commun.sh
# Sortie des étapes de préparation, gardée pour la dire en cas d'échec.
prep=target/essai/scenario-noyau-preparation.txt
mkdir -p target/essai
: >"$prep"

mode="avec KVM"
if [[ "${1:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
[[ -x target/chaine/rustc-hote/bin/rustc ]] || {
    echo "scenario-noyau : target/chaine/rustc-hote absent (scripts/chaine.sh --rustc)" >&2
    exit 2
}
preparer "$prep" scripts/std.sh exemples/lanceur
preparer "$prep" scripts/std.sh exemples/noyau
preparer "$prep" scripts/toolchain-image.sh
# Douze `rustc` : 8 min avec KVM, 40 à 58 min sans selon la charge de la
# machine (la lecture de `rustc` en prend une bonne part) ; la seconde
# passe et la fin demandent encore quelques minutes.
export PYRITE_TOOLCHAIN=1 PYRITE_MEMOIRE=1536 PYRITE_RESERVE=1200M PYRITE_QUOTA=1100M
export PYRITE_QUOTA_ENFANT=$((1000 << 20))
if [[ -n "${PYRITE_SANS_KVM:-}" ]]; then
    export PYRITE_DELAI=14400
else
    export PYRITE_DELAI=3600
fi

code=0
out="$(scripts/silex-run.sh target/exemples/x86_64-unknown-silex/release/std-noyau \
    $((880 << 20)) $((640 << 20)) 2>&1)" || code=$?
failed=0
((code == 0)) || { echo "std-noyau : code $code, attendu 0" >&2; failed=1; }
grep -E "^(diff at|silex |host )" <<<"$out" >&2 || true
for line in "sbuild: exit 0, 12 built" "kernel crates: 12 rlibs identical to the host" \
    "sbuild again: 0 built, 12 fresh" "bye"; do
    grep -qF -- "$line" <<<"$out" || { echo "std-noyau : ligne absente : $line" >&2; failed=1; }
done
! grep -qF FAILED <<<"$out" || { echo "std-noyau : FAILED" >&2; failed=1; }
grep -F 'measure:' <<<"$out" || true
if ((failed)); then
    echo "--- sortie" >&2
    echo "$out" | grep -v "soft-float\|^ *|$\|= note\|warning: 1 warning\|^$" >&2
    echo "ÉCHEC kernel-crate-on-silex ($mode)" >&2
    exit 1
fi
echo "réussi kernel-crate-on-silex ($mode)"
