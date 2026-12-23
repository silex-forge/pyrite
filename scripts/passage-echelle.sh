#!/usr/bin/env bash
# Contrôle de passage à l'échelle : sous KVM, quatre fils qui allouent et
# libèrent en même temps (exemples/tas-concurrent, même travail total sur 1
# et sur 4 cœurs) ne doivent pas mettre plus de temps sur 4 cœurs que sur 1.
#
# Ce que la CI a vu (memchr, de 0.18.0 à 0.19.2) : sur 4 cœurs sans KVM, la
# suite dépassait le délai de `silex-run.sh`. Le tas de processus de Basalte
# n'a qu'un verrou ; ses attendants appelaient `thread_yield` en boucle
# (Basalte 0.29.0), puis `futex_wait` et `futex_wake` (0.33.1), des appels
# qui prennent le verrou global du noyau.
#
# Seuil : médianes de trois mesures, 4 cœurs au plus égal à 1 cœur (facteur
# 1). Mesuré le 2026-12-23, 4 fils × 2 000 000 tours, en ms :
#
#   tas                          KVM 1 c  KVM 4 c  rapport
#   Basalte 0.29.0 (yield)           240      471     1,96
#   Basalte 0.33.1 (futex)           346     1855     5,36
#   attente active seule             497     2846     5,73
#   glibc sur l'hôte (arènes)        260      160     0,62 (0,40 à 0,81)
#
# Un tas à un seul verrou reste au-dessus de 1 quel que soit le verrou ; un
# tas à caches par fil, comme glibc, passe dessous même sur un hôte chargé.
# Le facteur 1 laisse ainsi la moitié de marge de chaque côté. Sous KVM et
# non sous émulation : l'émulation (TCG) sérialise autrement les cœurs, et
# l'attente active y semblait saine (0,66) alors qu'elle est la pire sous
# KVM.
#
# Non bloquant tant que Basalte n'a pas de caches par fil (attendus en
# 0.34.0) : `porte.sh` le lance et en affiche le verdict. Le script, lui,
# sort en échec quand le seuil n'est pas tenu.
#
# Usage : scripts/passage-echelle.sh
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/std.sh exemples/tas-concurrent >/dev/null
program=target/exemples/x86_64-unknown-silex/release/std-tas-concurrent

# Médiane de trois mesures, en millisecondes, sur `$1` cœurs.
median() {
    local runs=() smp="$1" line
    for _ in 1 2 3; do
        line="$(PYRITE_SMP="$smp" scripts/silex-run.sh "$program" 4 2000000 |
            grep -ao 'tas: .* ms')" || {
            echo "passage à l'échelle : tas-concurrent n'a pas fini sur $smp cœur(s)" >&2
            exit 1
        }
        runs+=("$(awk '{ print $(NF - 1) }' <<<"$line")")
    done
    printf '%s\n' "${runs[@]}" | sort -n | sed -n 2p
}

one="$(median 1)"
four="$(median 4)"
# Sans KVM (la CI hébergée), `pyrite-banc` passe en émulation : la mesure
# est affichée, sans verdict (voir le seuil ci-dessus).
if [[ ! -w /dev/kvm ]]; then
    echo "passage à l'échelle : 4 fils, 1 cœur $one ms, 4 cœurs $four ms (sans KVM, médianes de 3, sans verdict)"
    exit 0
fi
echo "passage à l'échelle : 4 fils, 1 cœur $one ms, 4 cœurs $four ms (KVM, médianes de 3)"
if ((four > one)); then
    echo "passage à l'échelle : 4 cœurs plus lents qu'un seul" >&2
    exit 1
fi
