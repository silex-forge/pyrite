#!/usr/bin/env bash
# Reprise d'une porte longue après une coupure (redémarrage, ssh perdu) :
# chaque étape verte laisse un marqueur, et une étape n'est sautée que si
# son marqueur porte exactement la clé de l'arbre essayé. À sourcer.
#
#   reprise_cle <empreinte de la chaîne>   # pose REPRISE_CLE
#   etape <id> <commande…>                 # lance, ou saute si déjà verte
#   reprise_tout                           # oublie tous les marqueurs
#
# La clé : le commit, le contenu de ce qui diffère de lui (fichiers suivis
# modifiés et fichiers non suivis) et l'empreinte de la chaîne. Une étape
# en échec ne laisse pas de marqueur ; un marqueur d'une autre clé est
# effacé avant de relancer l'étape. Dossier : REPRISE_DOSSIER
# (target/porte-chaine/reprise par défaut).

REPRISE_DOSSIER="${REPRISE_DOSSIER:-target/porte-chaine/reprise}"
REPRISE_CLE=""

# Pose REPRISE_CLE pour l'arbre courant et l'empreinte de chaîne `$1`.
reprise_cle() {
    local commit tree
    commit="$(git rev-parse HEAD)"
    tree="$(
        {
            git diff HEAD --binary
            git ls-files -o --exclude-standard -z | sort -z | xargs -0 -r sha256sum
        } | sha256sum | cut -d' ' -f1
    )"
    REPRISE_CLE="commit=$commit arbre=$tree chaine=${1:?reprise_cle demande l empreinte de la chaîne}"
}

# Lance `$2…` sous le nom `$1`, ou le saute si son marqueur porte la clé.
etape() {
    local id="${1:?etape demande un nom}" mark
    shift
    [[ -n "$REPRISE_CLE" ]] || {
        echo "reprise : clé non posée (reprise_cle)" >&2
        return 1
    }
    mark="$REPRISE_DOSSIER/$id"
    if [[ -f "$mark" && "$(cat "$mark")" == "$REPRISE_CLE" ]]; then
        echo "reprise : $id déjà vert pour cet arbre, sauté"
        return 0
    fi
    rm -f "$mark"
    # Rendu explicite : sous un `if` ou un `||`, `set -e` ne joue pas.
    "$@" || return
    mkdir -p "$REPRISE_DOSSIER"
    printf '%s\n' "$REPRISE_CLE" >"$mark"
}

# Oublie tous les marqueurs : tout sera rejoué.
reprise_tout() {
    rm -rf "$REPRISE_DOSSIER"
}
