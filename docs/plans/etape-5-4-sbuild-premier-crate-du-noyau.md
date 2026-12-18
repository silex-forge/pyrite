# Jalon 5.4 — `sbuild` ; premier crate `no_std` du noyau construit sur Silex (0.10.0)

Plan du jalon 5.4 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : un projet de plusieurs crates avec `build.rs` et dépendances
vendues se construit sur Silex ; **une crate `no_std` du noyau**
(`lib/frame-alloc`, puis `lib/cap`) se construit pour
`x86_64-unknown-none` sur Silex, octets identiques à l'hôte.

**État (0.14.0)** : tâche 1 faite, sur l'hôte (conception de l'étape 5,
11.7) : `sbuild` lit le plan de `cargo metadata`, résout lui-même les
fonctionnalités (celles du plan unifient les dépendances de
développement : écart à la tâche 1, qui les y prenait), construit le
graphe des bibliothèques et reconstruit selon le contenu ;
`sbuild-vs-cargo` sur les 24 bibliothèques `no_std` de Basalte (`dev` et
`release`) et un espace d'essai ; `sbuild` est construit pour Silex
(exécutable conforme), pas encore lancé sous Silex. Découpage du reste :
0.15.0, `kernel-crate-on-silex` (`core` et `alloc` de `x86_64-unknown-none`
dans `/toolchain`, `sbuild` sous Silex, `.rlib` identiques à celles que
le même `rustc` fait sur l'hôte, tests de logique sous Silex) ; 0.16.0,
tâches 2 à 4 (`build.rs` en bac à sable, `-j`, verrou, `vendor/`,
`sbuild-build`) ; `build-latency` attend le terminal. Ni `frame-alloc`,
ni `cap`, ni leurs dépendances n'ont d'assembleur : le trampoline 16
bits de `silex-as` attend le noyau entier (5.6).

**État (0.15.0)** : `kernel-crate-on-silex` fait (conception 11.8) :
`core` et `alloc` de `x86_64-unknown-none` sous `/toolchain`, `sbuild`
lancé sous Silex construit `frame-alloc` et `cap` avec leurs dépendances
(douze bibliothèques) par le `rustc` de Silex, `.rlib` identiques à
l'octet à celles du `rustc` de l'hôte avec Cranelift (comparées octet à
octet, ce qui vaut la somme SHA-256), seconde passe sans rien refaire ;
avec et sans KVM. Écarts : la référence n'est pas le `rustc` de l'étape 1
(lié statiquement, il ne charge pas le moteur Cranelift) mais
`toolchain/rustc-hote`, mêmes sources et mêmes options de session ; les
essais de logique de `frame-alloc` et `cap` ne sont pas lancés sous
Silex : `scripts/essais.sh` les construit avec `-Zbuild-std`, et
`basalte-arch` y voit deux `core` (E0152) ; reporté. Les images
projetées de Basalte v0.17.0 ne servent pas encore (lancement de
`rustc` sans copie : version suivante).

**État (0.16.0)** : tâches 2 à 4 faites (conception 11.9) : `build.rs`
compilés pour l'hôte et lancés, environnement et instructions de cargo,
fonctionnalités de l'hôte résolues à part ; `-j` borné par la mémoire
(`--memory`, `--job-memory`, refus `quota.memory` avant tout
lancement) ; verrou `.sbuild-lock` ; sources de `vendor/`. Sous Silex,
chaque script dans son bac à sable (deux poignées dérivées : espace de
travail en lecture seule, `OUT_DIR` en écriture ; correctif 0022 de
`std`). Scénario `sbuild-build` avec et sans KVM. Reste
`build-latency`, qui attend le terminal.

**Preuves**

| Scénario | Critère |
|---|---|
| `sbuild-build` | projet de 3 crates (`build.rs`, fonctionnalités, profil) ; `-j` = réserve calculée ; refus au-delà du quota avec `quota.memory` |
| `kernel-crate-on-silex` | `lib/frame-alloc` et `lib/cap` pour `x86_64-unknown-none` : `.rlib` identiques à l'hôte (SHA-256) ; leurs tests de logique construits pour Silex passent sur Silex |
| `build-latency` | latence de frappe p99 < 16 ms pendant la construction |
| `sbuild-vs-cargo` (hôte) | pour l'espace de travail Silex, `sbuild` sur l'hôte lance les mêmes `rustc` (arguments normalisés) que `cargo build -v` |

**Tâches**

1. Hôte : `sbuild` lit `Cargo.toml`, `Cargo.lock`, `vendor/`, et un
   **plan résolu** produit sur l'hôte par `cargo metadata --format-version 1
   --filter-platform <cible>` (fonctionnalités résolues) ; graphe d'unités,
   empreintes (contenu + options, pas seulement les dates). Tests de
   l'hôte contre `cargo build -v` (`sbuild-vs-cargo`). (0.9.1)
2. ∥ `build.rs` : variables (`OUT_DIR`, `CARGO_CFG_*`, `TARGET`…),
   `cargo:rustc-cfg`, `rerun-if-changed` ; script lancé avec `/src` en
   lecture, `OUT_DIR` seul en écriture. (0.9.2)
3. ∥ Ordonnancement : `-j N` (réserve de `rt`, mémoire estimée), un seul
   `sbuild` par `/target` (verrou par fichier créé exclusivement, à
   défaut de `File::lock`). (0.9.3)
4. `sbuild-build` ; `build-latency`. (0.9.4)
5. `kernel-crate-on-silex`. (0.9.5)
6. Manuel, version 0.10.0.
