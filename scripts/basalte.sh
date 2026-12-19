#!/usr/bin/env bash
# Pose Basalte, à la révision de `basalte.rev`, dans target/basalte :
# on y construit le chargeur (Galet, à la révision qu'épingle Basalte), ses
# commandes `cargo xtask image` et `cargo xtask esp` composent l'image de
# démarrage des essais, et `std` y prend `basalte-sys` (fonctionnalité
# `rustc-dep-of-std`, publiée par Basalte 0.11.0 : exigence amont A8).
# Les correctifs provisoires de toolchain/amont/basalte-*.patch, s'il y en
# a (aucun depuis Pyrite 0.5.1 : A21 est publiée par Basalte 0.13.0), sont
# appliqués à cette copie seulement.
#
# Source de la copie : PYRITE_BASALTE_SOURCE, sinon le dépôt frère
# `../basalte`, sinon le dépôt public. Le dépôt source n'est jamais
# modifié. Le chargeur vient de BASALTE_GALET_SOURCE, sinon du dépôt frère
# `../galet`, sinon du dépôt public (règle de Basalte).
#
# Usage : scripts/basalte.sh [--build]
#   sans option : la copie seulement (rapide) ;
#   --build : en plus, le chargeur et les outils de Basalte (lourd : sous
#   un plafond de mémoire sur une machine partagée).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
source scripts/commun.sh

rev="$(tr -d '[:space:]' <basalte.rev)"
[[ "$rev" =~ ^[0-9a-f]{40}$ ]] || {
    echo "basalte.rev : 40 chiffres hexadécimaux attendus" >&2
    exit 1
}
source="${PYRITE_BASALTE_SOURCE:-}"
if [[ -z "$source" ]]; then
    if [[ -d ../basalte/.git ]]; then
        source="$root/../basalte"
    else
        source="https://github.com/silex-forge/basalte.git"
    fi
fi

# Copie `dir` à la révision épinglée.
checkout() {
    local dir="$1"
    if [[ ! -d "$dir/.git" ]]; then
        mkdir -p target
        reseau git clone -q "$source" "$dir"
    fi
    if [[ "$(git -C "$dir" rev-parse HEAD)" != "$rev" ]]; then
        git -C "$dir" checkout -q -- .
        reseau git -C "$dir" fetch -q "$source"
        git -C "$dir" checkout -q --detach "$rev"
    fi
}

checkout target/basalte

# Correctifs provisoires de la copie (jamais du dépôt de Basalte), en
# attendant l'exigence amont qu'ils mettent en œuvre ; appliqués une fois.
for patch in toolchain/amont/basalte-*.patch; do
    [[ -f "$patch" ]] || continue
    if ! git -C target/basalte apply --reverse --check "$root/$patch" 2>/dev/null; then
        git -C target/basalte apply "$root/$patch" || {
            echo "le correctif $patch ne s'applique pas" >&2
            exit 1
        }
    fi
done

# Les crates de registre que porte le Cargo.lock de Basalte, dans le cache
# de cargo : depuis Basalte 0.11.0 il nomme `rustc-std-workspace-core`
# (crates.io, fonctionnalité `rustc-dep-of-std`), et cargo l'exige dès
# qu'il lit ce verrou, même `--offline` (`cargo metadata` de l'essai
# `basalte` de sbuild, porte de la CI au CARGO_HOME vide).
reseau cargo fetch -q --locked --manifest-path target/basalte/Cargo.toml

[[ "${1:-}" == "--build" ]] || exit 0

stamp=target/basalte/target/pyrite-rev
if [[ -f "$stamp" && "$(cat "$stamp")" == "$rev" ]]; then
    echo "Basalte $rev : déjà construit"
    exit 0
fi
if [[ -z "${BASALTE_GALET_SOURCE:-}" && -d ../galet/.git ]]; then
    export BASALTE_GALET_SOURCE="$root/../galet"
fi
(cd target/basalte && cargo xtask build)
echo "$rev" >"$stamp"
echo "Basalte $rev : chargeur et outils construits"
