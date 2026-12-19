#!/usr/bin/env bash
# Scénario `sbuild-build` (jalon 5.4) : sous Silex, `exemples/scripts`
# lance `/toolchain/bin/sbuild` sur l'espace d'essai des scripts de
# construction (`toolchain/sbuild/tests/scripts`, copié sous
# `/toolchain/essais/scripts` avec son plan) : trois crates pour
# `x86_64-unknown-none` en `release`, deux `build.rs` compilés pour Silex,
# liés par `/toolchain/bin/wild` et lancés dans leur bac à sable (sources
# en lecture seule, `OUT_DIR` seul en écriture), `cfg-if` copié par
# `cargo vendor`. Attendu : refus `quota.memory` sans rien lancer quand une
# unité ne tient pas ; `-j 4` ramené à 3 par la mémoire ; sept unités et
# deux scripts ; le bac à sable vu de l'intérieur ; les quatre `.rlib` de
# la cible identiques à l'octet à celles du `rustc` de l'hôte avec
# Cranelift (scripts/toolchain-image.sh) ; une seconde passe sans rien.
#
# La machine a 4 Gio, le lanceur 2,7 Gio, le programme 2,6 Gio, `sbuild`
# 2,4 Gio, chaque `rustc` ou script 700 Mio (le quart pour l'éditeur de
# liens que `rustc` lance).
#
# Usage : scripts/scenario-scripts.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/commun.sh
# Sortie des étapes de préparation, gardée pour la dire en cas d'échec.
prep=target/essai/scenario-scripts-preparation.txt
mkdir -p target/essai
: >"$prep"

mode="avec KVM"
if [[ "${1:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
[[ -x target/chaine/rustc-hote/bin/rustc ]] || {
    echo "scenario-scripts : target/chaine/rustc-hote absent (scripts/chaine.sh --rustc)" >&2
    exit 2
}
preparer "$prep" scripts/std.sh exemples/lanceur
preparer "$prep" scripts/std.sh exemples/scripts
preparer "$prep" scripts/toolchain-image.sh
# Une dizaine de lancements de `rustc` : près d'une heure sans KVM (douze
# en prennent 58 min dans kernel-crate-on-silex).
export PYRITE_TOOLCHAIN=1 PYRITE_MEMOIRE=4096 PYRITE_RESERVE=2900M PYRITE_QUOTA=2700M
export PYRITE_QUOTA_ENFANT=$((2600 << 20))
if [[ -n "${PYRITE_SANS_KVM:-}" ]]; then
    export PYRITE_DELAI=5400
else
    export PYRITE_DELAI=1800
fi

code=0
out="$(scripts/silex-run.sh target/exemples/x86_64-unknown-silex/release/std-scripts \
    $((2400 << 20)) $((700 << 20)) 2>&1)" || code=$?
failed=0
((code == 0)) || { echo "std-scripts : code $code, attendu 0" >&2; failed=1; }
grep -E "^(diff at|silex |host )" <<<"$out" >&2 || true
for line in "quota.memory: refused, nothing built" "jobs: 3 of 4" \
    "sbuild: exit 0, 7 built, 2 scripts run" \
    "sandbox: toolchain hidden, source read-only, OUT_DIR writable" \
    "generated: carres.rs as on the host" "scripts crates: 4 rlibs identical to the host" \
    "sbuild again: 0 built, 0 scripts run" "bye"; do
    grep -qF -- "$line" <<<"$out" || { echo "std-scripts : ligne absente : $line" >&2; failed=1; }
done
! grep -qF FAILED <<<"$out" || { echo "std-scripts : FAILED" >&2; failed=1; }
grep -F 'measure:' <<<"$out" || true
grep -F 'script saw:' <<<"$out" || true
if ((failed)); then
    echo "--- sortie" >&2
    echo "$out" | grep -v "soft-float\|^ *|$\|= note\|warning: 1 warning\|^$" >&2
    echo "ÉCHEC sbuild-build ($mode)" >&2
    exit 1
fi
echo "réussi sbuild-build ($mode)"
