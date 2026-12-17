# Jalon 5.1 — `rustc` pour Silex construit sur l'hôte ; décisions (0.7.0, 0.8.0)

Plan du jalon 5.1 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**État (0.7.0)** : le jalon est découpé en versions publiables. La 0.7.0
livre la tâche 0 (ci-dessous), préalable aux autres : la vraie chaîne
reconstruite par `x.py` **sur l'hôte et pour l'hôte**, cible
`x86_64-unknown-silex` intégrée au compilateur, `std` de Silex, `cargo`
et `rust-lld` (`scripts/chaine.sh`, liée à rustup sous le nom `pyrite`) ;
exemples, scénarios et essais Rust construits par elle sans
`RUSTC_BOOTSTRAP` ; essais unitaires de `std` par `x.py test`
(`scripts/chaine.sh --essais`) ; porte de la chaîne
(`scripts/porte-chaine.sh`) ; coût mesuré (conception de l'étape 5,
11.1).

**État (0.8.0)** : les tâches 1 et 2 sont livrées — `rustc` construit
pour Silex, statique, Cranelift seul, sans LLVM
(`scripts/chaine.sh --rustc`, conception de l'étape 5, 11.2), et la
preuve `rustc-version` passée sous QEMU avec et sans KVM (scénario
`rustc-silex` : `rustc -vV`, `--print cfg`, analyse d'un fichier lu au
service d'Ardoise). Les tâches 3 à 6 (`clif-kernel`, `wild`, `silex-pe`,
rapport) viennent dans les versions suivantes ; la numérotation 0.6.x
ci-dessous, antérieure à la 0.6.0 livrée, est caduque.

**État (0.10.0)** : `rustc` compile sous Silex — `/toolchain` (la `std`
de la cible et `rustc`, volume Ardoise en lecture seule servi par
`pyrite-toolchaind`) monté dans l'espace de noms ; `bonjour.rs` écrit sur
le volume d'Ardoise devient `/bonjour.o` (conception de l'étape 5,
11.3). L'éditeur de liens (`wild`, tâche 4) et le lancement de
l'exécutable (jalon 5.2) viennent ensuite.

**État (0.11.0)** : premier « bonjour » compilé, lié et lancé sous
Silex — `wild` (tâche 4, en partie : `libwild` 0.10.0 avec un système de
fichiers `std::fs`, pour les exécutables de l'espace utilisateur ; le
script `linker.ld` du noyau et la comparaison à LLD restent) est
`/toolchain/bin/wild` ; `rustc -C linker=/toolchain/bin/wild` donne
`/bonjour`, que `std::process::Command` lance et qui écrit `bonjour`
(conception de l'étape 5, 11.4 ; c'est aussi la preuve du jalon 5.2,
macros procédurales mises à part). Restent `clif-kernel`, `silex-pe` et
le rapport.

0. Chaîne croisée par `x.py` sur l'hôte : archive de sources 1.96.0
   vérifiée, correctifs du compilateur (`toolchain/compilateur/` : cible
   intégrée, `bootstrap`, `rustdoc`) et de `library/`
   (`toolchain/patches/`), `toolchain/bootstrap.toml` ; même
   spécification que `toolchain/x86_64-unknown-silex.attendu.json` ;
   aucun chemin de la machine de construction dans les exécutables.
   (0.7.0, livré)

**Prouve** : la chaîne S1 se construit ; `rustc` tourne sur Silex ;
chaque « à vérifier » d'É5 (14) est tranché par une mesure ; le point de
décision de [`faisabilite.md`](../etude/faisabilite.md) (4.3, 4) est franchi ou déclenché.

**Preuves**

| Scénario / test | Ce qu'il prouve |
|---|---|
| `rustc-version` | `rustc -vV` sur Silex : `host: x86_64-unknown-silex`, `LLVM version` **absent** |
| hôte `no-llvm` | aucun symbole `LLVM*` ni `llvm::` dans le binaire `rustc` pour Silex ; taille consignée |
| hôte `clif-kernel` | le noyau et le chargeur actuels construits **sur l'hôte** par cg_clif + `wild` démarrent (`boot` vert) **et** passent `check-codegen` |
| hôte `wild-linux` | `wild` (version compatible 1.96) lie `rustc` pour Linux, l'espace utilisateur Silex et le noyau ; binaires comparés à LLD section par section |
| rapport `docs/etude/etude-5.1.md` | inventaire chiffré des correctifs (lignes, fichiers, par composant) ; mémoire et temps mesurés |

**Tâches**

1. ∥ `bootstrap.toml` de la chaîne : hôte `x86_64-unknown-silex`,
   `codegen-backends = ["cranelift"]` pour cette cible ; vérifier que
   LLVM n'est pas construit pour elle (sinon correctif de `bootstrap`).
   (0.8.0, livré : `x.py build rustc_codegen_cranelift` ne
   construit pas LLVM pour Silex, une fois `rust-lld` et
   `llvm-bitcode-linker` écartés pour un compilateur hébergé sur Silex
   par le correctif de `bootstrap`)
2. ∥ `rustc` statique : `rustc_driver` en `rlib` pour Silex (correctif de
   `crate-type`), `rustc-main` lié statiquement ; `memmap` → `Vec`
   (`cfg(target_os = "silex")`) ; `stacker` (repli par allocation, comme
   Motor) ; `jobserver` (variante générique vérifiée). Test hôte :
   construction ; test Silex : `rustc-version`. (0.8.0, livré : correctif
   `toolchain/compilateur/0002`, programme d'entrée
   `toolchain/rustc-silex/main.rs` ; `stacker` sur le repli de Hermit ;
   `jobserver` compilé tel quel ; aucun symbole de LLVM, vérifié par la
   porte de la chaîne ; scénario `rustc-silex`)
3. ∥ `clif-kernel` sur l'hôte : construire noyau et chargeur avec cg_clif
   (chaîne de l'hôte), `check-codegen` ; si SSE : correctif de cg_clif
   (fonctions de la cible respectées) **ou** remontée au propriétaire
   (S3). (0.6.3)
4. ∥ `wild` : choix de la version, script `linker.ld` du noyau, `/DISCARD/`,
   `PHDRS FLAGS`, `--orphan-handling` (ou contrôle équivalent par
   `xtask` : sections orphelines listées depuis l'ELF produit). (0.6.4)
5. ∥ `silex-pe` (ELF → PE32+) sur l'hôte, utilisé par la construction
   ordinaire ; comparaison avec la sortie actuelle de `rust-lld` en mode
   PE (démarrage OVMF identique). (0.6.5)
6. Rapport d'étude ; décisions ; mise à jour d'É5. (0.6.6)
7. Version 0.7.0.
