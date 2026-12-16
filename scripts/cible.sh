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
