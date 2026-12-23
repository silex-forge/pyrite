#!/usr/bin/env bash
# Essai de scripts/reprise.sh, dans un dépôt jetable : une étape verte est
# sautée au second passage, une étape en échec ne l'est pas, un arbre ou
# une chaîne qui change fait tout rejouer, `reprise_tout` aussi.
#
# Usage : scripts/essai-reprise.sh
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
work="$root/target/essai/reprise"
rm -rf "$work"
mkdir -p "$work"
cd "$work"
git init -q
git -c user.name=essai -c user.email=essai@localhost commit -q --allow-empty -m départ
echo '/target/' >.gitignore
git add .gitignore
git -c user.name=essai -c user.email=essai@localhost commit -q -m ignore
export REPRISE_DOSSIER="$work/target/reprise"
# shellcheck source=scripts/reprise.sh
source "$root/scripts/reprise.sh"

fail() {
    echo "essai de la reprise : $*" >&2
    exit 1
}
runs=0
count() { runs=$((runs + 1)); }
broken() { return 3; }

reprise_cle chaine-1
etape a count
etape b count
((runs == 2)) || fail "premier passage : $runs étapes lancées"
etape a count
etape b count
((runs == 2)) || fail "second passage : une étape verte relancée"

# Une étape en échec ne laisse pas de marqueur : relancée au passage suivant.
if (etape c broken); then fail "l'échec n'a pas été rendu"; fi
[[ ! -e "$REPRISE_DOSSIER/c" ]] || fail "marqueur laissé par une étape en échec"

# Un fichier non suivi change la clé : tout est relancé.
echo nouveau >fichier
reprise_cle chaine-1
etape a count
((runs == 3)) || fail "arbre changé : étape sautée"
# Le même arbre : sautée.
etape a count
((runs == 3)) || fail "même arbre : étape relancée"
# Son contenu change : relancée.
echo autre >fichier
reprise_cle chaine-1
etape a count
((runs == 4)) || fail "contenu changé : étape sautée"

# Une autre empreinte de la chaîne : relancée.
reprise_cle chaine-2
etape a count
((runs == 5)) || fail "chaîne changée : étape sautée"

# Un nouveau commit : relancée.
git add fichier
git -c user.name=essai -c user.email=essai@localhost commit -q -m fichier
reprise_cle chaine-2
etape a count
((runs == 6)) || fail "commit changé : étape sautée"

# Tout rejouer.
reprise_tout
etape a count
((runs == 7)) || fail "reprise_tout : étape sautée"

# Sans clé : refus.
REPRISE_CLE="" # lue par etape (reprise.sh)
export REPRISE_CLE
if (etape d count) 2>/dev/null; then fail "étape lancée sans clé"; fi

echo "reprise : sautée si verte pour le même arbre et la même chaîne, rejouée sinon"
