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
#   liste un dossier, lit des métadonnées, se voit refuser la sortie de
#   son sous-arbre, écrit (créer, écrire sur plusieurs messages, ajouter,
#   relire, renommer, copier, supprimer, dossiers, `sync_all`) et mesure
#   un `sleep` de 10 ms ; QEMU sort avec 33.
# - `std-fils` (exemples/fils) : avec `ardoised`, le programme crée des
#   fils, les synchronise (`Mutex`, `Condvar`, `RwLock`, `Once`, `park`,
#   canaux, `scope`), emploie `thread_local!` (valeurs propres à chaque
#   fil, `.tdata` recopiée, destructeurs à la fin du fil), réemploie les
#   places des fils, borne les piles, tire les clés de `HashMap` et lit des
#   fichiers depuis quatre fils à la fois ; QEMU sort avec 33.
# - `std-unwind` (exemples/deroulement, `panic = unwind`) : `catch_unwind`
#   rattrape une panique, le déroulement détruit ce que tiennent trois
#   cadres, `join` rend la panique d'un fil, un `Mutex` est empoisonné ;
#   une panique dans un destructeur pendant un déroulement mène à `abort` :
#   `init: check std failed` ; QEMU sort avec 35.
# - `std-pile` (exemples/pile) : un fil déborde de sa pile ; la page de
#   garde fait une faute, que le relais de faute du fil reconnaît : `thread
#   '<unknown>' has overflowed its stack`, puis `abort` : `init: check std
#   failed`, jamais la ligne d'après ni de panique ; QEMU sort avec 35.
# - `std-process` (exemples/processus, avec `ardoised`) : le programme
#   lance `std-enfant` (exemples/enfant, dans l'image de démarrage, absent
#   du manifeste) par `std::process::Command` : arguments, environnement,
#   dossier, tuyaux dans les deux sens (1 Mio par `cat`), code de sortie,
#   faute de l'enfant (vecteur et adresse), débordement de sa pile, journal
#   et fichiers transmis (`+give`), sortie fermée, mise à mort, programme absent, mesure
#   d'`output()` ; QEMU sort avec 33.
# - `std-process-relais` : les mêmes programmes, journal et fichiers
#   déclarés sans `+give` : l'enfant n'a pas de fichiers (`no files`) et
#   sa sortie héritée passe par le relais du parent (`own log: no`) ;
#   QEMU sort avec 33.
#
# `--smp <n>` donne n cœurs à la machine (1 par défaut).
#
# L'image et la partition de démarrage sont faites par les commandes de
# Basalte (`cargo xtask image`, `cargo xtask esp`) dans la copie épinglée
# target/basalte : `init`, le noyau et le chargeur sont ceux de la même
# révision que `basalte-sys`. Noyau livré, sans appels de développement.
# La machine est démarrée et le journal jugé par `pyrite-banc`
# (crates/pyrite-banc), sur le banc QEMU commun `gres-banc` de Grès.
#
# Usage : scripts/scenario.sh <scénario> [--sans-kvm] [--smp <n>]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

usage="usage : scripts/scenario.sh <std-hello|std-panique|std-fs|std-fils|std-pile|std-unwind|std-process|std-process-relais> [--sans-kvm] [--smp <n>]"
name="${1:?$usage}"
shift
services=()
children=()
binary=
kvm=1
smp=1
while (($#)); do
    case "$1" in
        --sans-kvm) kvm=0 ;;
        --smp)
            smp="${2:?$usage}"
            shift
            ;;
        *)
            echo "$usage" >&2
            exit 1
            ;;
    esac
    shift
done

case "$name" in
    std-hello)
        program=exemples/hello
        expected=(
            "std: hello from std"
            "std: 1 + 2 + ... + 100 = 5050 (100 values on the heap)"
            "std: unsupported: fs args env; a thread joined"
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
            "std: refused: escape not found, absent not found, not a directory, exists"
            "std: write: 1000 bytes in, appended, read back"
            "std: rename, copy, remove: done"
            "std: dirs: create_dir_all, remove_dir_all, listed back"
            "std: sync_all: volume validated"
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
    std-fils)
        program=exemples/fils
        expected=(
            "fs: serving home"
            "std: spawn and join: 42, name ouvrier"
            "std: mutex: 4 threads x 10000 = 40000"
            "std: thread_local: own values, .tdata copied, 4 destructors run"
            "std: condvar: 100 items handed over"
            "std: rwlock: 4 readers and a writer agree"
            "std: once: initialised once by 8 threads"
            "std: park: woken by unpark"
            "std: channel: 1000 messages from 4 threads"
            "std: scope: borrowed sum 5050"
            "std: sleep: 4 threads slept together"
            "std: slots: 200 spawned and joined, 60 detached reclaimed"
            "std: stack: 4 MiB granted, 1 GiB refused (InvalidInput)"
            "std: hashmap: random keys differ between threads"
            "std: fs: 4 threads x 25 reads, same text"
            "std: available_parallelism: "
            "std: mutex uncontended: "
            "std: bye"
            "init: all checks passed"
        )
        refused=("std: FAILED" "panicked")
        services=(ardoised)
        exit_expected=33
        ;;
    std-pile)
        program=exemples/pile
        expected=(
            "std: overflowing a thread's stack"
            "std: thread '<unknown>' has overflowed its stack"
            "std: fatal runtime error: stack overflow, aborting"
            "init: check std failed"
        )
        refused=("std: survived the overflow" "panicked")
        exit_expected=35
        ;;
    std-process)
        program=exemples/processus
        children=(exemples/enfant)
        expected=(
            "fs: serving home"
            "std: self: pid known, no args, cwd /, cores "
            "std: echo: args un deux, env PYRITE=oui, cwd /Documents, relative read, stdin echoed, stderr apart, exit code 7"
            "std: cat: 1 MiB through a pipe, same bytes"
            "std: fatal fault: vector 0x000000000000000e at 0x0000000000000010"
            "std: fault: vector 14 at 0x10"
            "std: thread 'main' has overflowed its stack"
            "std: fatal runtime error: stack overflow, aborting"
            "std: overflow: the child aborted"
            "std: inherited line, own log: yes"
            "std: inherit: done"
            "std: null: nothing written"
            "std: kill: killed, stdout ends, stdin broken"
            "std: missing: NotFound"
            "std: output: "
            "std: bye"
            "init: all checks passed"
        )
        refused=("std: FAILED" "panicked" "must not be seen" "survived")
        services=(ardoised)
        exit_expected=33
        ;;
    std-process-relais)
        program=exemples/processus
        binary=std-process
        children=(exemples/enfant)
        expected=(
            "fs: serving home"
            "std: self: pid known, no args, cwd /, cores "
            "std: echo: args un deux, env PYRITE=oui, cwd /Documents, no files, stdin echoed, stderr apart, exit code 7"
            "std: cat: 1 MiB through a pipe, same bytes"
            "std: fatal fault: vector 0x000000000000000e at 0x0000000000000010"
            "std: fault: vector 14 at 0x10"
            "std: thread 'main' has overflowed its stack"
            "std: fatal runtime error: stack overflow, aborting"
            "std: overflow: the child aborted"
            "std: inherited line, own log: no"
            "std: inherit: done"
            "std: null: nothing written"
            "std: kill: killed, stdout ends, stdin broken"
            "std: missing: NotFound"
            "std: output: "
            "std: bye"
            "init: all checks passed"
        )
        refused=("std: FAILED" "panicked" "must not be seen" "survived")
        services=(ardoised)
        exit_expected=33
        ;;
    std-unwind)
        program=exemples/deroulement
        expected=(
            "std: catch_unwind: caught \"on purpose\""
            "std: unwinding: 3 destructors run"
            "std: thread panic: join gives Err \"in a thread\""
            "std: mutex: poisoned by a panicking thread"
            "std: panic in a destructor while unwinding: abort expected"
            "panic in a destructor during cleanup"
            "init: check std failed"
        )
        refused=("std: FAILED" "std: survived")
        exit_expected=35
        ;;
    *)
        echo "scénario inconnu : $name" >&2
        exit 1
        ;;
esac

scripts/std.sh "$program"
scripts/basalte.sh --build
# Le programme porte le nom du scénario, sauf variante d'un autre.
binary="${binary:-$name}"
images=(--program "$binary=$root/target/exemples/x86_64-unknown-silex/release/$binary")
# Les enfants : dans l'image de démarrage, absents du manifeste ; le
# programme les lance lui-même par leur nom de paquet.
for child in "${children[@]}"; do
    scripts/std.sh "$child"
    child_name=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$child/Cargo.toml" | head -1)
    images+=(--program "$child_name=$root/target/exemples/x86_64-unknown-silex/release/$child_name")
done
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
args=(--esp "$work/esp" --travail "$work" --sortie "$exit_expected" --delai 180 --smp "$smp")
((kvm)) || args+=(--sans-kvm)
for line in "${expected[@]}"; do
    args+=(--attendu "$line")
done
for line in "${refused[@]}"; do
    args+=(--interdit "$line")
done
cargo build -q --locked -p pyrite-banc
if target/debug/pyrite-banc "${args[@]}"; then
    echo "$name : réussi ($smp cœur(s))"
else
    echo "$name : ÉCHEC (journal : $work/serie.log)" >&2
    exit 1
fi
