#!/usr/bin/env bash
# Essai de la cible : la spécification que `rustc` lit dans
# toolchain/x86_64-unknown-silex.json, une fois complétée par lui
# (`--print target-spec-json`), doit être exactement
# toolchain/x86_64-unknown-silex.attendu.json. Un champ ajouté, retiré ou
# changé par une autre version de `rustc` (ou par une retouche du fichier
# source) fait échouer l'essai : le fichier attendu se relit et se met à
# jour à la main, jamais en recopiant la sortie sans la lire.
#
# `RUSTC_BOOTSTRAP=1` pour cette commande seulement : la chaîne stable
# refuse sinon `-Zunstable-options`.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target
RUSTC_BOOTSTRAP=1 rustc -Zunstable-options --print target-spec-json \
    --target toolchain/x86_64-unknown-silex.json >target/spec.json
if ! diff -u toolchain/x86_64-unknown-silex.attendu.json target/spec.json; then
    echo "cible : la spécification lue par rustc diffère du fichier attendu" >&2
    exit 1
fi
echo "cible : spécification conforme au fichier attendu"

# Avec la chaîne de Pyrite (PYRITE_CHAINE=1, scripts/chaine.sh) : la cible
# intégrée au compilateur doit donner la même spécification.
if [[ "${PYRITE_CHAINE:-0}" == 1 ]]; then
    RUSTC_BOOTSTRAP=1 rustup run pyrite rustc -Zunstable-options --print target-spec-json \
        --target x86_64-unknown-silex >target/spec-integree.json
    python3 -I - toolchain/x86_64-unknown-silex.attendu.json target/spec-integree.json <<'PY'
import json, sys
expected, got = (json.load(open(path)) for path in sys.argv[1:3])
if expected != got:
    keys = sorted(set(expected) | set(got))
    for key in keys:
        if expected.get(key) != got.get(key):
            print(f"  {key} : attendu {expected.get(key)!r}, lu {got.get(key)!r}", file=sys.stderr)
    sys.exit("cible : la cible intégrée à la chaîne diffère du fichier attendu")
print("cible : la cible intégrée à la chaîne de Pyrite donne la même spécification")
PY
fi
