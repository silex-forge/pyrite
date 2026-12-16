#!/usr/bin/env bash
# Pose Basalte, à la révision de `basalte.rev`, en deux copies sous target/ :
#
# - target/basalte : intacte ; on y construit le chargeur (Galet, à la
#   révision qu'épingle Basalte), et ses commandes `cargo xtask image` et
#   `cargo xtask esp` composent l'image de démarrage des essais ;
# - target/basalte-std : la même révision, plus le correctif
#   toolchain/amont/basalte-0001-rustc-dep-of-std.patch (exigence amont A8 :
#   fonctionnalité `rustc-dep-of-std`), d'où `std` prend `basalte-sys`.
#   Provisoire : retiré dès que Basalte publie cette fonctionnalité.
#
# Source des copies : PYRITE_BASALTE_SOURCE, sinon le dépôt frère
# `../basalte`, sinon le dépôt public. Le dépôt source n'est jamais
# modifié. Le chargeur vient de BASALTE_GALET_SOURCE, sinon du dépôt frère
# `../galet`, sinon du dépôt public (règle de Basalte).
#
# Usage : scripts/basalte.sh [--build]
#   sans option : les deux copies seulement (rapide) ;
#   --build : en plus, le chargeur et les outils de Basalte (lourd : sous
#   un plafond de mémoire sur une machine partagée).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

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
        git clone -q "$source" "$dir"
    fi
    if [[ "$(git -C "$dir" rev-parse HEAD)" != "$rev" ]]; then
        git -C "$dir" checkout -q -- .
        git -C "$dir" fetch -q "$source"
        git -C "$dir" checkout -q --detach "$rev"
    fi
}

checkout target/basalte
checkout target/basalte-std
patch="$root/toolchain/amont/basalte-0001-rustc-dep-of-std.patch"
# Déjà posé (même révision, même correctif) : rien à toucher, pour que
# `std` ne soit pas reconstruite.
if ! git -C target/basalte-std apply --reverse --check "$patch" 2>/dev/null; then
    git -C target/basalte-std checkout -q -- .
    git -C target/basalte-std apply "$patch"
fi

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
