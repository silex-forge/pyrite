#!/usr/bin/env bash
# `llvm-vs-clif` (jalon 5.7, conception 7.4) : le noyau Basalte construit
# par LLVM (`xtask`, sur l'hôte) contre le même noyau construit par
# Cranelift (sous Silex, scénario `kernel-on-silex`, ou sur l'hôte : ils
# sont identiques à l'octet).
#
# Mesures :
# - tailles des trois segments (texte, données constantes, données) ;
# - cadres de pile (`cadres` : total, plus grand, `objects::init`) ;
# - temps de démarrage jusqu'à `init` (`user: init entered at N ms`), avec
#   KVM, médiane de cinq démarrages de `std-enfant quick` ;
# - instructions refusées par `check-codegen`.
# Décision mécanique de la conception (7.4) : si Cranelift reste à moins
# de 10 % de LLVM sur toutes ces mesures, les versions livrées passent à
# la construction sur Silex ; sinon elles restent construites par LLVM.
#
# Usage : scripts/llvm-contre-clif.sh <noyau construit par Cranelift>
set -euo pipefail
cd "$(dirname "$0")/.."
clif="$(realpath "${1:?usage : scripts/llvm-contre-clif.sh <noyau Cranelift>}")"
llvm=target/basalte/target/x86_64-unknown-none/release/basalte-kernel
controle=target/controle-hote/debug
CARGO_TARGET_DIR=target/controle-hote cargo build -q --locked --manifest-path toolchain/controle/Cargo.toml
[[ -f "$llvm" ]] || scripts/basalte.sh --build >/dev/null

segments() {
    readelf -lW "$1" | awk '$1 == "LOAD" { printf "%d ", strtonum($6) }'
}

frames() {
    local total biggest init
    total=$("$controle/cadres" "$1" 1 | awk '/^cadres/ { print $(NF-3) }')
    biggest=$("$controle/cadres" "$1" 1 | awk 'NR == 1 { print $1 }')
    init=$("$controle/cadres" "$1" 0 basalte_kernel::objects::init | awk 'NR == 1 { print $1 }')
    echo "$total $biggest $init"
}

# Médiane de cinq démarrages : la ligne `user: init entered at N ms`.
boot() {
    local kernel="$1" times=() n
    for _ in 1 2 3 4 5; do
        rm -rf target/essai/silex-run/std-enfant-0-1
        PYRITE_GARDER=1 PYRITE_NOYAU="$kernel" scripts/silex-run.sh \
            target/exemples/x86_64-unknown-silex/release/std-enfant quick >/dev/null
        n=$(sed -n 's/.*user: init entered at \([0-9]*\) ms.*/\1/p' \
            target/essai/silex-run/std-enfant-0-1/serie.log | head -1)
        times+=("$n")
    done
    printf '%s\n' "${times[@]}" | sort -n | sed -n 3p
}

refused() {
    "$controle/check-codegen" --permis toolchain/controle/permis-basalte.txt "$1" |
        awk '/^check-codegen/ { print $(NF-1) }'
}

scripts/std.sh exemples/lanceur >/dev/null 2>&1
scripts/std.sh exemples/enfant >/dev/null 2>&1

read -r lt lr ld <<<"$(segments "$llvm")"
read -r ct cr cd <<<"$(segments "$clif")"
read -r lf lb li <<<"$(frames "$llvm")"
read -r cf cb ci <<<"$(frames "$clif")"
lboot=$(boot "$(realpath "$llvm")")
cboot=$(boot "$clif")
lref=$(refused "$llvm")
cref=$(refused "$clif")

ratio() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%+.0f %%", (b - a) * 100 / a }'; }
printf '| Mesure | LLVM | Cranelift | Écart |\n|---|---|---|---|\n'
printf '| texte (octets) | %d | %d | %s |\n' "$lt" "$ct" "$(ratio "$lt" "$ct")"
printf '| données constantes (octets) | %d | %d | %s |\n' "$lr" "$cr" "$(ratio "$lr" "$cr")"
printf '| données (octets) | %d | %d | %s |\n' "$ld" "$cd" "$(ratio "$ld" "$cd")"
printf '| cadres de pile, total (octets) | %d | %d | %s |\n' "$lf" "$cf" "$(ratio "$lf" "$cf")"
printf '| plus grand cadre (octets) | %d | %d | %s |\n' "$lb" "$cb" "$(ratio "$lb" "$cb")"
printf '| cadre de `objects::init` (octets) | %d | %d | %s |\n' "$li" "$ci" "$(ratio "$li" "$ci")"
printf '| démarrage jusqu'"'"'à `init`, KVM (ms, médiane de 5) | %d | %d | %s |\n' "$lboot" "$cboot" "$(ratio "$lboot" "$cboot")"
printf '| instructions refusées (`check-codegen`) | %d | %d | |\n' "$lref" "$cref"
worst=$(awk -v a="$lt $lr $ld $lf $lb $li $lboot" -v b="$ct $cr $cd $cf $cb $ci $cboot" 'BEGIN {
    n = split(a, x, " "); split(b, y, " "); w = 0
    for (i = 1; i <= n; i++) { d = (y[i] - x[i]) * 100 / x[i]; if (d > w) w = d }
    printf "%.0f", w }')
if ((worst < 10)); then
    echo "décision (7.4) : Cranelift à moins de 10 % partout (pire : +$worst %) : versions livrées construites sur Silex"
else
    echo "décision (7.4) : Cranelift à +$worst % sur la pire mesure : versions livrées construites par LLVM"
fi
