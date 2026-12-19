# Fonctions communes des scripts, à charger par `source` :
#
# - `reseau <commande…>` : pour une étape qui va sur le réseau (`cargo
#   fetch`, `git clone`, `git fetch`, `curl`). Attend d'abord que le nom
#   `crates.io` se résolve (120 s au plus), lance la commande, et en cas
#   d'échec attend encore le réseau puis la relance une fois. Le réseau de
#   la machine de développement peut se couper une minute (essais Wi-Fi).
# - `preparer <journal> <commande…>` : une étape de préparation d'un
#   scénario ; sa sortie va dans le journal (ajoutée), et en cas d'échec
#   les 200 dernières lignes sont écrites sur la sortie d'erreur avant de
#   sortir avec le code de la commande.

# Attend, 120 s au plus, que `crates.io` se résolve ; ne fait jamais
# échouer l'appelant (la commande dira elle-même ce qui manque).
attendre_reseau() {
    local waited=0
    until getent hosts crates.io >/dev/null 2>&1; do
        if ((waited >= 120)); then
            echo "réseau : crates.io toujours introuvable après 120 s" >&2
            return 0
        fi
        if ((waited == 0)); then
            echo "réseau : crates.io introuvable, attente (120 s au plus)" >&2
        fi
        sleep 5
        waited=$((waited + 5))
    done
}

reseau() {
    attendre_reseau
    if "$@"; then
        return 0
    fi
    echo "réseau : échec de « $* », nouvel essai" >&2
    attendre_reseau
    "$@"
}

preparer() {
    local log="$1" code=0
    shift
    echo "== $*" >>"$log"
    "$@" >>"$log" 2>&1 || code=$?
    if ((code != 0)); then
        echo "préparation en échec (code $code) : $*" >&2
        echo "-- fin de $log :" >&2
        tail -200 "$log" >&2
        exit "$code"
    fi
}
