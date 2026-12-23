#!/usr/bin/env bash
# Porte de qualité de Pyrite, à passer en entier avant chaque version.
#
# 1. format (espace de travail de l'hôte et programmes d'exemple), puis
#    dépendances git : `dependances.toml` relu par `gres-dependances
#    verifier` de Grès (scripts/dependances.sh : chaque frère épinglé par
#    son SHA, jamais par une étiquette), et délais : le seul délai allongé
#    (memchr sur 4 cœurs sans KVM, posé par ci.yml) ne l'est nulle part
#    ailleurs (scripts/delais.sh), et reprise de la porte de la chaîne
#    (scripts/essai-reprise.sh : étape verte sautée pour le même arbre et
#    la même chaîne seulement) ;
# 2. clippy de l'hôte, avertissements refusés ;
# 3. essais de l'hôte, puis sous Miri (nightly épinglée, seule étape qui
#    l'emploie) ;
# 4. clippy de `silex-rt-std` pour la cible (son module `sys`, qui parle au
#    noyau, ne se compile que là) ;
# 5. documentation de `silex-rt-std` sans lien cassé (hôte et cible), et
#    essai de la spécification de la cible (scripts/cible.sh) ;
# 6. `std` et exemples construits pour la cible ; les exécutables sont
#    statiques, indépendants de la position, sans symbole indéfini (ni
#    `libc` ni C), sans `PT_INTERP`, avec un `PT_TLS` (variables locales
#    des fils, que le chargeur de Basalte accepte depuis 0.11.0) et leurs
#    en-têtes de programme dans le premier segment (`std` y lit le modèle
#    du bloc de chaque fil), vérifiés par scripts/conformes.sh ;
# 7. scénarios QEMU `std-hello`, `std-panique`, `std-fs`, `std-fils` (1 et
#    4 cœurs), `std-pile`, `std-unwind`, `std-process` et
#    `std-process-relais` (qui lancent `std-enfant`), avec KVM (s'il est là) et sans KVM, jugés par
#    `pyrite-banc` sur le banc commun `gres-banc` ; puis passage à
#    l'échelle (scripts/passage-echelle.sh, `tas-concurrent` sous KVM sur
#    1 et 4 cœurs), lancé et affiché mais non bloquant tant que le tas de
#    Basalte n'a qu'un verrou ;
# 8. essais Rust sous Silex (jalon 4.5) : `cargo test` de `exemples/
#    essais-std`, de `coretests`, `alloctests` et des essais d'intégration
#    de `std` (scripts/bibliotheque.sh), et des crates ordinaires de
#    essais/crates.txt, lancé sur l'hôte puis sous Silex
#    (`scripts/silex-run.sh`, le `runner` de Cargo), avec KVM sur 1 et 4
#    cœurs et sans KVM, quatre machines QEMU à la fois
#    (scripts/essais-tous.sh), mêmes issues essai par essai hors écarts
#    écrits (essais/exclusions.txt) ; un essai qui échoue exprès
#    (`--ignored`) rend 101 et `FAILED` ;
# 9. outils de toolchain/ (wild, silex-as, sbuild, controle) : format,
#    clippy, essais ; `check-codegen` sur le noyau de Basalte construit
#    par LLVM (ni écriture de l'état étendu ni accès sous `rsp`) ;
# 10. dossiers de construction sous 10 Gio, hors de la chaîne de Pyrite
#    (target/chaine, scripts/chaine.sh, qui a sa porte :
#    scripts/porte-chaine.sh).
#
# Usage : scripts/porte.sh
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
MIRI_NIGHTLY="${PYRITE_MIRI_NIGHTLY:-nightly-2026-12-06}"
step() { printf '\n== %s\n' "$*"; }

step "format"
cargo fmt --all --check
for example in exemples/*/; do
    cargo fmt --manifest-path "$example/Cargo.toml" --check
done

step "dépendances git (dependances.toml, gres-dependances verifier)"
scripts/dependances.sh

step "délais (seul memchr sur 4 cœurs sans KVM allongé, par ci.yml)"
scripts/delais.sh

step "reprise de la porte de la chaîne (scripts/reprise.sh)"
scripts/essai-reprise.sh

# `silex-rt-std` prend `basalte-sys` dans la copie épinglée de Basalte et
# `ardoise-proto` dans celle d'Ardoise.
scripts/basalte.sh
scripts/ardoise.sh

step "clippy (hôte)"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "essais (hôte)"
cargo test --workspace --locked

step "essais sous Miri ($MIRI_NIGHTLY)"
cargo "+$MIRI_NIGHTLY" miri test --workspace --locked

step "clippy (cible x86_64-unknown-silex)"
RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$root/target/clippy-silex" \
    cargo clippy -p silex-rt-std --no-deps --locked \
    --target toolchain/x86_64-unknown-silex.json \
    -Zbuild-std=core,alloc -Zjson-target-spec -- -D warnings

step "documentation de silex-rt-std (hôte et cible), avertissements refusés"
RUSTDOCFLAGS="-D warnings" cargo doc -p silex-rt-std --no-deps --locked -q
RUSTDOCFLAGS="-D warnings" RUSTC_BOOTSTRAP=1 CARGO_TARGET_DIR="$root/target/clippy-silex" \
    cargo doc -p silex-rt-std --no-deps --locked -q \
    --target toolchain/x86_64-unknown-silex.json \
    -Zbuild-std=core,alloc -Zjson-target-spec

step "service de la chaîne (pyrite-toolchaind, cible x86_64-unknown-none)"
scripts/ardoise.sh --build
cargo fmt --manifest-path services/pyrite-toolchaind/Cargo.toml --check
sep=$'\x1f'
CARGO_TARGET_DIR="$root/target/pyrite-services" \
    CARGO_ENCODED_RUSTFLAGS="-C${sep}relocation-model=pie${sep}-C${sep}link-arg=-zseparate-loadable-segments" \
    cargo clippy --manifest-path services/pyrite-toolchaind/Cargo.toml --locked --release \
    --target x86_64-unknown-none -- -D warnings

# Outils de l'hôte essayés sans informations de débogage : elles
# pèseraient des Gio dans target/ pour rien.
step "éditeur de liens (toolchain/wild, hôte : format, clippy, essais)"
scripts/crates.sh >/dev/null
cargo fmt --manifest-path toolchain/wild/Cargo.toml --check
CARGO_TARGET_DIR="$root/target/wild-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo clippy --manifest-path toolchain/wild/Cargo.toml --locked --all-targets -- -D warnings
CARGO_TARGET_DIR="$root/target/wild-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo test --manifest-path toolchain/wild/Cargo.toml --locked -q

step "assembleur (toolchain/silex-as, hôte : format, clippy, essais contre GNU as)"
cargo fmt --manifest-path toolchain/silex-as/Cargo.toml --check
CARGO_TARGET_DIR="$root/target/silex-as-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo clippy --manifest-path toolchain/silex-as/Cargo.toml --locked --all-targets -- -D warnings
CARGO_TARGET_DIR="$root/target/silex-as-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo test --manifest-path toolchain/silex-as/Cargo.toml --locked -q

step "pilote de construction (toolchain/sbuild, hôte : format, clippy, essais, sbuild-vs-cargo sur Basalte)"
cargo fmt --manifest-path toolchain/sbuild/Cargo.toml --check
CARGO_TARGET_DIR="$root/target/sbuild-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo clippy --manifest-path toolchain/sbuild/Cargo.toml --locked --all-targets -- -D warnings
SBUILD_BASALTE="$root/target/basalte" CARGO_TARGET_DIR="$root/target/sbuild-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo test --manifest-path toolchain/sbuild/Cargo.toml --locked -q

step "contrôles (toolchain/controle, hôte : format, clippy, essais)"
cargo fmt --manifest-path toolchain/controle/Cargo.toml --check
CARGO_TARGET_DIR="$root/target/controle-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo clippy --manifest-path toolchain/controle/Cargo.toml --locked --all-targets -- -D warnings
CARGO_TARGET_DIR="$root/target/controle-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo test --manifest-path toolchain/controle/Cargo.toml --locked -q
CARGO_TARGET_DIR="$root/target/controle-hote" CARGO_PROFILE_DEV_DEBUG=0 \
    cargo build --manifest-path toolchain/controle/Cargo.toml --locked -q

step "cible"
scripts/cible.sh

step "std et exemples pour la cible"
for example in exemples/*/ toolchain/wild toolchain/silex-as toolchain/sbuild; do
    scripts/std.sh "$example"
done
scripts/conformes.sh

for scenario in std-hello std-panique std-fs std-fils std-pile std-unwind std-process std-process-relais; do
    step "scénario $scenario"
    scripts/scenario.sh "$scenario"
    scripts/scenario.sh "$scenario" --sans-kvm
done
step "scénario std-fils sur 4 cœurs"
scripts/scenario.sh std-fils --smp 4
scripts/scenario.sh std-fils --smp 4 --sans-kvm

step "passage à l'échelle (non bloquant : tas de Basalte à un seul verrou)"
# Rouge tant que Basalte n'a pas de caches par fil dans le tas de processus
# (limite écrite au README) : le verdict est affiché, la porte continue.
scripts/passage-echelle.sh ||
    echo "passage à l'échelle : seuil non tenu (non bloquant, voir la limite au README)"

step "essais Rust sous Silex"
started="$(date +%s)"
scripts/essais-tous.sh --jobs 4 kvm tcg kvm-smp4
echo "essais Rust sous Silex : $(($(date +%s) - started)) s"
# Un échec se voit : l'essai `fails_on_purpose` (ignoré d'ordinaire).
if scripts/std.sh exemples/essais-std --test --tests -- --ignored >target/essais/echec.txt 2>&1; then
    echo "un essai en échec sous Silex n'a pas fait échouer cargo test" >&2
    exit 1
fi
grep -q '^test tests::fails_on_purpose ... FAILED' target/essais/echec.txt || {
    echo "l'échec voulu n'est pas rapporté" >&2
    exit 1
}
echo "échec voulu : rapporté, cargo test en échec"

step "check-codegen sur le noyau de Basalte construit par LLVM"
# Le noyau de `xtask`, que les scénarios viennent de construire : ni
# écriture de l'état étendu ni accès sous `rsp`, hors de l'`asm!` permis.
target/controle-hote/debug/check-codegen --permis toolchain/controle/permis-basalte.txt \
    target/basalte/target/x86_64-unknown-none/release/basalte-kernel

step "taille des dossiers de construction"
# Sans la chaîne de Pyrite (target/chaine, scripts/chaine.sh), à part.
used="$(du -sk --exclude=target/chaine target | cut -f1)"
echo "target, hors chaîne : $((used / 1024)) Mio"
((used < 10 * 1024 * 1024)) || {
    echo "target dépasse 10 Gio" >&2
    exit 1
}

printf '\nporte verte\n'
