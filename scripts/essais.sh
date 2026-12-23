#!/usr/bin/env bash
# Lance les essais Rust d'une crate (`cargo test --release --tests`) sur
# l'hôte puis sous Silex (scripts/std.sh <crate> --test, une machine QEMU
# par exécutable d'essai), et compare les deux listes : même nom, même
# issue (`ok`, `ignored`, `FAILED`) pour chaque essai. Les écarts voulus
# sont écrits, avec leur raison, dans essais/exclusions.txt : un essai
# `absent` (compilé sur l'hôte seulement, par exemple `cfg(unix)`) est
# retiré de la liste de l'hôte ; un essai `saute` (il demande ce que
# Silex n'a pas, par exemple le réseau) est sauté des deux côtés. Les
# deux exécutions doivent réussir, aucun essai en échec.
#
# Usage : scripts/essais.sh <dossier de la crate> [--sans-kvm] [--smp <cœurs>]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
crate="${1:?usage : scripts/essais.sh <dossier de la crate> [--sans-kvm] [--smp <cœurs>]}"
shift
kvm="avec KVM"
export PYRITE_SANS_KVM=0 PYRITE_SMP=1
while (($#)); do
    case "$1" in
    --sans-kvm) PYRITE_SANS_KVM=1 kvm="sans KVM" ;;
    --smp)
        PYRITE_SMP="${2:?--smp demande un nombre de cœurs}"
        shift
        ;;
    *)
        echo "essais : option inconnue : $1" >&2
        exit 2
        ;;
    esac
    shift
done
mode="$kvm, $PYRITE_SMP cœur(s)"
name="$(basename "$crate")"
# Délai de memchr sur 4 cœurs sans KVM, posé par la CI seule
# (`PYRITE_DELAI_MEMCHR_SMP4` dans .github/workflows/ci.yml) : 7 min 30
# observées, au-delà des 600 s par défaut, tas de Basalte à un seul verrou
# (exigence amont A28). Sans la variable, rien ne change ; scripts/delais.sh
# vérifie qu'elle n'est posée ni lue ailleurs.
if [[ -n "${PYRITE_DELAI_MEMCHR_SMP4:-}" && $name == memchr-* && $PYRITE_SMP == 4 ]] &&
    [[ $PYRITE_SANS_KVM == 1 || ! -w /dev/kvm ]]; then
    export PYRITE_DELAI="$PYRITE_DELAI_MEMCHR_SMP4"
fi
# Essais lancés : la 4ᵉ colonne de essais/crates.txt pour une crate
# ordinaire ; pour les essais de la bibliothèque de Rust
# (scripts/bibliotheque.sh), ses cibles d'essai sans les bancs de mesure,
# construites sur l'hôte avec RUSTC_BOOTSTRAP=1 (fonctionnalités
# instables) ; `--tests` sinon.
host_env=()
case "$crate" in
*/bibliotheque/coretests) selection="--test coretests" host_env=(RUSTC_BOOTSTRAP=1) ;;
*/bibliotheque/alloctests)
    selection="--lib --test alloctests --test vec_deque_alloc_error"
    host_env=(RUSTC_BOOTSTRAP=1)
    ;;
*/bibliotheque/stdtests) selection="--tests" host_env=(RUSTC_BOOTSTRAP=1) ;;
*) selection="$(awk -v crate="$name" '!/^#/ && $1 "-" $2 == crate { print $4 }' essais/crates.txt)" ;;
esac
read -ra selection <<<"${selection:---tests}"
work="$root/target/essais/$name/$PYRITE_SANS_KVM-$PYRITE_SMP"
mkdir -p "$work"

# Les lignes qui disent l'issue de chaque essai, triées (l'ordre des
# essais n'est pas fixé), sans les essais exclus.
outcomes() {
    grep -aE '^test .* \.\.\. ' "$1" | sort | grep -avxF -f "$2" || true
}

# Essais sautés des deux côtés, par leur nom exact.
skips=()
while read -r skipped; do
    skips+=(--skip "$skipped")
done < <(awk -v crate="$name" '$1 == crate && $2 == "saute" { print $3 }' essais/exclusions.txt)
harness=()
((${#skips[@]} == 0)) || harness=(-- --exact "${skips[@]}")
# Sous Silex, les essais de `stdtests` passent un à un : la std de Silex
# tient 64 fils vivants, et plusieurs essais qui en lancent chacun une
# vingtaine épuisaient les places ensemble sur plusieurs cœurs (ResourceBusy,
# au hasard de l'ordre). Seuls, ils restent sous la borne (ceux qui la
# dépassent sont sautés, voir essais/exclusions.txt).
target_harness=("${harness[@]}")
if [[ "$name" == stdtests ]]; then
    ((${#target_harness[@]} > 0)) || target_harness=(--)
    target_harness+=(--test-threads=1)
fi

env "${host_env[@]}" CARGO_TARGET_DIR="$root/target/essais-hote" \
    cargo test --release "${selection[@]}" --manifest-path "$crate/Cargo.toml" "${harness[@]}" >"$work/hote.txt" 2>&1 || {
    tail -30 "$work/hote.txt" >&2
    echo "essais $name : échec sur l'hôte" >&2
    exit 1
}
# Avec la chaîne de Pyrite (PYRITE_CHAINE=1), les essais de la
# bibliothèque de Rust demandent aussi pour la cible ses fonctionnalités
# instables ; la voie légère pose RUSTC_BOOTSTRAP d'elle-même.
target_env=()
[[ "${PYRITE_CHAINE:-0}" == 1 ]] && target_env=("${host_env[@]}")
env "${target_env[@]}" scripts/std.sh "$crate" --test "${selection[@]}" "${target_harness[@]}" >"$work/silex.txt" 2>&1 || {
    grep -avE '^\s+(Compiling|Updating|Downloaded|Downloading|Finished)' "$work/silex.txt" | tail -40 >&2
    echo "essais $name : échec sous Silex ($mode)" >&2
    exit 1
}
# Lignes de l'hôte à retirer : `test <nom> ... ok` des essais absents.
awk -v crate="$name" '$1 == crate && $2 == "absent" { print "test " $3 " ... ok" }' essais/exclusions.txt >"$work/exclus"
excluded="$(($(wc -l <"$work/exclus") + ${#skips[@]} / 2))"
echo "__aucun__" >>"$work/exclus"
outcomes "$work/hote.txt" "$work/exclus" >"$work/hote.issues"
outcomes "$work/silex.txt" /dev/null >"$work/silex.issues"
if grep -aE '^test result: ' "$work/silex.txt" | grep -avq ' 0 failed;'; then
    echo "essais $name : un essai a échoué sous Silex ($mode)" >&2
    exit 1
fi
if ! diff -u "$work/hote.issues" "$work/silex.issues" >"$work/ecarts.diff"; then
    cat "$work/ecarts.diff" >&2
    echo "essais $name : l'hôte et Silex diffèrent ($mode)" >&2
    exit 1
fi
count="$(grep -c ' \.\.\. ' "$work/silex.issues" || true)"
echo "essais $name : $count essais, mêmes issues sur l'hôte et sous Silex ($mode), $excluded exclu(s)"
