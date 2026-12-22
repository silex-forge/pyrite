#!/usr/bin/env bash
# Vérifie les exécutables des exemples construits pour la cible
# (scripts/std.sh), par la voie légère ou par la chaîne de Pyrite :
# indépendants de la position, sans interpréteur, avec un segment PT_TLS,
# en-têtes de programme dans le premier segment à l'adresse 0, aucun
# segment à la fois inscriptible et exécutable (W^X : depuis Basalte
# 0.28.0, le chargeur refuse de le projeter), aucun symbole indéfini,
# aucun chemin de la machine de construction.
set -euo pipefail
cd "$(dirname "$0")/.."
for elf in target/exemples/x86_64-unknown-silex/release/{std-{hello,panique,fs,fils,pile,unwind,process,enfant,compilation,noyau,scripts,essais-noyau,noyau-entier},pyrite-lanceur,silex-as,sbuild}; do
    header="$(readelf -hW "$elf")"
    segments="$(readelf -lW "$elf")"
    undefined="$(readelf -sW "$elf" | awk '$7 == "UND" && $8 != ""')"
    grep -q 'DYN (' <<<"$header" || {
        echo "$elf : pas un exécutable indépendant de la position" >&2
        exit 1
    }
    if grep -q 'INTERP' <<<"$segments"; then
        echo "$elf : segment PT_INTERP" >&2
        exit 1
    fi
    grep -q '^ *TLS ' <<<"$segments" || {
        echo "$elf : pas de segment PT_TLS" >&2
        exit 1
    }
    # `PHDR` dans le premier `LOAD`, à l'adresse 0 : `std` lit les en-têtes
    # de programme à `__ehdr_start`.
    awk '$1 == "LOAD" { print $3; exit }' <<<"$segments" | grep -qx '0x0000000000000000' || {
        echo "$elf : premier segment pas à l'adresse 0" >&2
        exit 1
    }
    # W^X : drapeaux `RWE` d'un `LOAD` (readelf les écrit d'un seul mot).
    if awk '$1 == "LOAD" && $(NF - 1) ~ /W/ && $(NF - 1) ~ /E/' <<<"$segments" | grep -q .; then
        echo "$elf : segment inscriptible et exécutable" >&2
        exit 1
    fi
    if [[ -n "$undefined" ]]; then
        echo "$elf : symboles indéfinis :" >&2
        echo "$undefined" >&2
        exit 1
    fi
    if strings "$elf" | grep -q "$HOME"; then
        echo "$elf : contient un chemin de la machine de construction" >&2
        exit 1
    fi
    echo "$elf : $(stat -c %s "$elf") octets, conforme"
done
