#!/usr/bin/env bash
# Vérifie `dependances.toml` par l'outil de Grès, `gres-dependances verifier` :
# chaque dépendance git des `Cargo.toml` déclarée à son SHA (jamais à une
# étiquette, qui se déplace), le `Cargo.lock` à ce SHA, chaque chemin déclaré
# présent (`basalte.rev`, `ardoise.rev`, correctifs de Rust), licences
# compatibles.
#
# L'outil est pris à la révision de Grès 0.5.1 ci-dessous, construit par
# `cargo install --locked` sous `target/gres-dependances` (l'outil n'a pas de
# dépendance ; une fois construit, il n'est pas reconstruit). Ce n'est pas la
# révision de Grès que Pyrite compile (`gres-banc`, déclarée au manifeste) :
# le manifeste refuse deux tables d'une même URL.
#
# Ce que l'outil ne couvre pas, et qui reste aux scripts de Pyrite : les
# crates du registre (`libwild`, `iced-x86`, `object`…), tenues par leur
# `Cargo.lock`, et l'archive de Rust, tenue par sa somme dans `chaine.sh`.
set -euo pipefail
cd "$(dirname "$0")/.."
tool_rev=928c27099216a9bde457e8acbda4f01693532223 # Grès 0.5.1
root=target/gres-dependances
bin="$root/bin/gres-dependances"
if [[ ! -x $bin || ! -f $root/.revision || $(cat "$root/.revision") != "$tool_rev" ]]; then
    cargo install --quiet --locked --force --root "$root" \
        --git https://github.com/silex-forge/gres --rev "$tool_rev" gres-dependances
    printf '%s' "$tool_rev" >"$root/.revision"
fi
"$bin" verifier --depot .
