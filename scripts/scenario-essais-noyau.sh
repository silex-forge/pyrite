#!/usr/bin/env bash
# Scénario `kernel-tests-on-silex` (jalon 5.5) : sous Silex,
# `exemples/essais-noyau` lance `/toolchain/bin/sbuild test` dans une copie
# de l'espace de travail de Basalte (`/toolchain/essais/basalte-complet`,
# sources seules, sans plan) : `sbuild` fait son plan, construit pour
# Silex `basalte-frame-alloc` et `basalte-cap` avec leurs dépendances de
# développement, lie les essais par `/toolchain/bin/wild` et les lance ;
# chacun doit finir sur `test result: ok.` (`#[should_panic]` compris :
# déroulement de Cranelift, Q8).
#
# `sbuild` reçoit 3400 Mio (PYRITE_SBUILD_MIO pour un autre quota, la
# machine suit) et chaque unité 1100 Mio : `sbuild` lance autant d'unités
# à la fois que son quota en porte, lui compris, et le dit quand il en
# lance moins que `-j 2` (essayé à 2400 Mio : une seule à la fois).
#
# Usage : scripts/scenario-essais-noyau.sh [--sans-kvm]
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/commun.sh
# Sortie des étapes de préparation, gardée pour la dire en cas d'échec.
prep=target/essai/scenario-essais-noyau-preparation.txt
mkdir -p target/essai
: >"$prep"

mode="avec KVM"
if [[ "${1:-}" == "--sans-kvm" ]]; then
    export PYRITE_SANS_KVM=1
    mode="sans KVM"
fi
preparer "$prep" scripts/ardoise.sh --build
preparer "$prep" scripts/std.sh exemples/lanceur
preparer "$prep" scripts/std.sh exemples/essais-noyau
preparer "$prep" scripts/toolchain-image.sh
# Quinze unités (bibliothèques et deux exécutables d'essais), puis les
# essais : 14 min avec KVM, 80 min sans, deux fois plus sur une machine
# chargée (délai : 90 min et 6 h, garde contre un blocage).
sbuild_mio=${PYRITE_SBUILD_MIO:-3400}
export PYRITE_TOOLCHAIN=1 PYRITE_WORK=1
# Machine : 4096 Mio jusqu'à 2400 Mio pour sbuild, 5120 au-delà.
export PYRITE_MEMOIRE=$((sbuild_mio > 2400 ? 5120 : 4096))
export PYRITE_RESERVE=$((sbuild_mio + 600))M PYRITE_QUOTA=$((sbuild_mio + 300))M
export PYRITE_QUOTA_ENFANT=$(((sbuild_mio + 200) << 20))
if [[ -n "${PYRITE_SANS_KVM:-}" ]]; then
    export PYRITE_DELAI=21600
else
    export PYRITE_DELAI=5400
fi

code=0
out="$(scripts/silex-run.sh target/exemples/x86_64-unknown-silex/release/std-essais-noyau \
    $((sbuild_mio << 20)) $((1100 << 20)) 2>&1)" || code=$?
failed=0
((code == 0)) || { echo "std-essais-noyau : code $code, attendu 0" >&2; failed=1; }
grep -E "^(diff at|silex |host )" <<<"$out" >&2 || true
for line in "plan: made by sbuild" "sbuild test: exit 0" \
    "tests: basalte-frame-alloc passed" "tests: basalte-cap passed" "bye"; do
    grep -qF -- "$line" <<<"$out" || { echo "std-essais-noyau : ligne absente : $line" >&2; failed=1; }
done
! grep -qF "no quota left" <<<"$out" || { echo "std-essais-noyau : quota épuisé" >&2; failed=1; }
grep -qF "sbuild: Jobs 2 (of 2;" <<<"$out" || { echo "std-essais-noyau : ligne Jobs absente" >&2; failed=1; }
if ((sbuild_mio <= 2400)); then
    # 2 × 1100 Mio tiendraient sans sbuild : il se compte et n'en lance qu'une.
    grep -qF "sbuild: Jobs reduced to 1 (sbuild uses" <<<"$out" ||
        { echo "std-essais-noyau : sbuild ne s'est pas ramené à une unité" >&2; failed=1; }
fi
grep -E 'sbuild: Jobs' <<<"$out" || true
! grep -qF FAILED <<<"$out" || { echo "std-essais-noyau : FAILED" >&2; failed=1; }
grep -F 'measure:' <<<"$out" || true
grep -F 'tests:' <<<"$out" || true
if ((failed)); then
    echo "--- sortie" >&2
    echo "$out" | grep -v "soft-float\|^ *|$\|= note\|warning: 1 warning\|^$" >&2
    echo "ÉCHEC kernel-tests-on-silex ($mode)" >&2
    exit 1
fi
echo "réussi kernel-tests-on-silex ($mode)"
