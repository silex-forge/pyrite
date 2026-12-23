#!/usr/bin/env bash
# Essai des scripts : le délai allongé de memchr n'est allongé que là où il
# est écrit. `PYRITE_DELAI_MEMCHR_SMP4` est posé par .github/workflows/ci.yml
# seul, à 1 500 s au plus (7 min 30 observées dans la CI), et lu par
# scripts/essais.sh seul, pour memchr sur 4 cœurs sans KVM ; ci.yml ne pose
# pas `PYRITE_DELAI` lui-même (il vaudrait pour tous les essais). Exigence
# amont A28 : à retirer, et le délai remis à 600 s, quand le tas de Basalte
# aura ses caches par fil.
#
# Usage : scripts/delais.sh
set -euo pipefail
cd "$(dirname "$0")/.."
fail() {
    echo "délais : $*" >&2
    exit 1
}
variable=PYRITE_DELAI_MEMCHR_SMP4
ci=.github/workflows/ci.yml

# Qui nomme la variable : ci.yml, essais.sh et cet essai, plus la
# documentation.
while read -r file; do
    case "$file" in
    "$ci" | scripts/essais.sh | scripts/delais.sh | CHANGELOG.md | README.md) ;;
    *) fail "$variable nommée dans $file" ;;
    esac
done < <(git grep -l "$variable" -- . || true)

# Posée une seule fois, dans ci.yml, à 1 500 s au plus.
mapfile -t set_lines < <(grep -nE "^\s*$variable:" "$ci" || true)
((${#set_lines[@]} == 1)) || fail "$variable posée ${#set_lines[@]} fois dans $ci (une attendue)"
value="$(sed -E "s/.*$variable:\s*\"?([0-9]+)\"?.*/\1/" <<<"${set_lines[0]}")"
[[ "$value" =~ ^[0-9]+$ ]] || fail "valeur illisible : ${set_lines[0]}"
((value <= 1500)) || fail "$variable vaut $value s, 1 500 au plus"
grep -nE "^\s*PYRITE_DELAI:" "$ci" && fail "$ci pose PYRITE_DELAI pour tous les essais"

# Lue une seule fois, par essais.sh, sous la condition memchr et 4 cœurs.
mapfile -t uses < <(grep -n "$variable" scripts/essais.sh | grep -v '^[0-9]*:\s*#' || true)
((${#uses[@]} == 2)) || fail "essais.sh emploie $variable ${#uses[@]} fois (deux attendues : condition et valeur)"
grep -q "\$name == memchr-\* && \$PYRITE_SMP == 4" scripts/essais.sh ||
    fail "essais.sh n'allonge plus le délai pour memchr sur 4 cœurs seulement"

echo "délais : $variable posée par ci.yml seul ($value s), lue par essais.sh seul (memchr, 4 cœurs, sans KVM)"
