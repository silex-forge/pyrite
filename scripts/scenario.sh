#!/usr/bin/env bash
# Scénarios QEMU de la `std` de Pyrite : un programme d'exemple, construit
# pour x86_64-unknown-silex (scripts/std.sh), est embarqué dans une image
# de Basalte (manifeste essais/<scénario>.silex) et démarré sous QEMU, avec
# KVM s'il est là, sinon (ou avec --sans-kvm) en émulation pure.
#
# - `std-hello` (exemples/hello) : ses cinq lignes au journal du noyau,
#   signées `std:`, puis `init: all checks passed` (fin avec 0) ; QEMU
#   sort avec 33 (arrêt réussi par le port de test de Basalte).
# - `std-panique` (exemples/panique) : la ligne d'avant la panique, le
#   message de panique, puis `init: check std failed` (fin par `abort`) ;
#   jamais la ligne d'après ; QEMU sort avec 35 (arrêt en échec).
# - `std-fs` (exemples/fichiers) : avec `ardoised`, le service de fichiers
#   d'Ardoise (scripts/ardoise.sh), le programme lit un fichier connu,
#   liste un dossier, lit des métadonnées, se voit refuser l'écriture et
#   la sortie de son sous-arbre, et mesure un `sleep` de 10 ms ; QEMU sort
#   avec 33.
#
# L'image et la partition de démarrage sont faites par les commandes de
# Basalte (`cargo xtask image`, `cargo xtask esp`) dans la copie épinglée
# target/basalte : `init`, le noyau et le chargeur sont ceux de la même
# révision que `basalte-sys`. Noyau livré, sans appels de développement.
# La machine est démarrée et le journal jugé par `pyrite-banc`
# (crates/pyrite-banc), sur le banc QEMU commun `gres-banc` de Grès.
#
# Usage : scripts/scenario.sh <std-hello|std-panique|std-fs> [--sans-kvm]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

name="${1:?usage : scripts/scenario.sh <std-hello|std-panique|std-fs> [--sans-kvm]}"
services=()
kvm=1
[[ "${2:-}" == "--sans-kvm" ]] && kvm=0

case "$name" in
    std-hello)
        program=exemples/hello
        expected=(
            "std: hello from std"
            "std: 1 + 2 + ... + 100 = 5050 (100 values on the heap)"
            "std: unsupported: fs thread args env"
            "std: time: sleep 1 ms, Instant, SystemTime, process::id"
            "std: bye from stderr"
            "init: all checks passed"
        )
        refused=()
        exit_expected=33
        ;;
    std-panique)
        program=exemples/panique
        expected=(
            "std: before the panic"
            "std: thread 'main' (1) panicked at src/main.rs:"
            "std: on purpose"
            "init: check std failed"
        )
        refused=("std: after the panic")
        exit_expected=35
        ;;
    std-fs)
        program=exemples/fichiers
        expected=(
            "fs: serving home"
            "std: read /Bienvenue.txt: first line: Bienvenue dans Silex."
            "std: list /: Bienvenue.txt Documents/ Images/"
            "std: metadata /Documents/Ardoise.txt: file, modified known"
            "std: seek and read: range"
            "std: refused: write unsupported, escape not found, absent not found, not a directory"
            "std: canonicalize: /Bienvenue.txt"
            "std: args and env: empty"
            "std: sleep 10 ms: at least 10 ms, under 1 s"
            "std: sleep 10 ms: measured "
            "std: bye"
            "init: all checks passed"
        )
        refused=("std: FAILED")
        services=(ardoised)
        exit_expected=33
        ;;
    *)
        echo "scénario inconnu : $name" >&2
        exit 1
        ;;
esac

scripts/std.sh "$program"
scripts/basalte.sh --build
images=(--program "$name=$root/target/exemples/x86_64-unknown-silex/release/$name")
if ((${#services[@]})); then
    scripts/ardoise.sh --build
    for service in "${services[@]}"; do
        images+=(--program "$service=$root/target/ardoise-services/x86_64-unknown-none/release/$service")
    done
fi

work="$root/target/essai/$name"
rm -rf "$work"
mkdir -p "$work/esp"
(
    cd target/basalte
    cargo xtask image --manifest "$root/essais/$name.silex" \
        "${images[@]}" --out "$work/boot.img"
    cargo xtask esp --loader target/run/esp/EFI/BOOT/BOOTX64.EFI \
        --image "$work/boot.img" --out "$work/esp"
)

# La machine et le jugement : pyrite-banc, sur le banc commun gres-banc
# (OVMF par PYRITE_OVMF_CODE et PYRITE_OVMF_VARS, sinon les chemins
# connus ; journal série relu borné).
args=(--esp "$work/esp" --travail "$work" --sortie "$exit_expected" --delai 180)
((kvm)) || args+=(--sans-kvm)
for line in "${expected[@]}"; do
    args+=(--attendu "$line")
done
for line in "${refused[@]}"; do
    args+=(--interdit "$line")
done
cargo build -q --locked -p pyrite-banc
if target/debug/pyrite-banc "${args[@]}"; then
    echo "$name : réussi"
else
    echo "$name : ÉCHEC (journal : $work/serie.log)" >&2
    exit 1
fi
