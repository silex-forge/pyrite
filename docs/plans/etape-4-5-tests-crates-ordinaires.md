# Jalon 4.5 — exécuteur de tests, `coretests`/`alloctests`/`std`, crates ordinaires (0.6.0)

Plan du jalon 4.5 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**État (0.6.1, livré en deux versions)** : en 0.6.0, l'exécuteur
(`scripts/silex-run.sh`, `runner` de Cargo, au lieu d'un `xtask
silex-run` : Pyrite n'a pas de `xtask`), `libtest` sur Silex
(`#[test]`, `#[should_panic]`, `#[ignore]`, filtres, code 101 d'un
échec), la comparaison hôte = Silex essai par essai
(`scripts/essais.sh`) pour `exemples/essais-std`, `smallvec`, `either`
et `fnv` ; `Path::is_absolute` corrigé (0012). En 0.6.1 :

- `coretests` (2 446 essais), `alloctests` (1 660) et les essais
  d'intégration de `library/std` (457) passent sous Silex comme sur
  l'hôte (scripts/bibliotheque.sh, conception 9.5) ; `memchr`,
  `hashbrown`, `regex` (essais de sa bibliothèque : ses essais
  d'intégration manquent à l'archive publiée), `regex-syntax` et
  `serde_json` aussi ;
- dépendances d'essai qui ne connaissaient pas Silex corrigées
  localement (`getrandom` 0.2, 0.3, 0.4 par `rdrand`, `atty`,
  `stacker` ; essais/crates-corrigees.txt, `toolchain/crates/`) ;
- les écarts sont écrits avec leur raison dans `essais/exclusions.txt`
  (au lieu de `toolchain/test-exclusions.toml`) : essais `absent`
  (`cfg(unix)` dans la crate) et `saute` (écriture de fichiers, réseau,
  chemin de l'exécutable, plus de 64 fils…) ;
- défauts de `std` trouvés et corrigés : `env::temp_dir()` et
  `env::split_paths()` paniquaient (0013), `Instant::now() - durée`
  débordait dans la première minute de la machine (0014) ;
- quatre machines QEMU à la fois (`scripts/essais-tous.sh --jobs`), avec
  KVM sur 1 et 4 cœurs et sans KVM, dans la porte ;
- sans KVM, un processeur émulé qui se dit Intel : `getrandom` refuse le
  `RDRAND` du `max` de QEMU, qui se dit AMD de famille 6.

Écarts restants :

- les essais unitaires de `std` (`src/**/tests.rs`) : ils demandent de
  construire `std` elle-même comme crate d'essai à côté de la `std` de la
  cible, ce que seul `x.py` sait faire (étape 5) ; essais de
  documentation non lancés ;
- la sortie passe par le journal du noyau (2 Kio par seconde, lignes de
  120 octets au plus) : le lanceur la cadence, un nom d'essai de plus de
  120 octets serait coupé ; demande A23 à Basalte (débit accordé par le
  manifeste, ou canal de sortie propre à l'exécuteur) ;
- `instant_monotonic_concurrent` (essais de `std`) est sauté depuis
  0.6.2 : 40 millions de lectures de l'horloge, chacune un appel au
  noyau, dépassaient 600 s sur la CI (KVM imbriqué, KPTI sans PCID) ;
  même contrôle à 20 000 lectures par fil dans `essais-std` ; demande
  A24 (horloge lisible sans appel au noyau) ;
- `-smp 8` non essayé ; la durée de la sélection est consignée au
  CHANGELOG.

**Prouve** : les suites de tests de `core`, `alloc` et une sélection de
`std` passent **sur Silex** avec le même nombre de réussites que sur
l'hôte (moins les exclusions justifiées) ; des crates ordinaires
construites sans modification tournent.

**Preuves**

| Scénario | Contenu | Critère |
|---|---|---|
| `std-tests-core` | `library/coretests` construit pour Silex (`x.py test --target x86_64-unknown-silex library/core` avec le `runner`) | liste des tests passés = celle de l'hôte, au test près ; écarts listés dans `toolchain/test-exclusions.toml` avec la raison |
| `std-tests-alloc` | `library/alloctests` | idem |
| `std-tests-std` | tests de `library/std` : `fs`, `thread`, `sync`, `process`, `collections`, `fmt`, `io`, `env`, `time`, `panic` | idem ; `net` exclu en bloc (étape 7) |
| `crates-tests` | `regex`, `serde_json`, `memchr`, `hashbrown`, `smallvec` (vendues, licences vérifiées) | `cargo test` hôte = Silex |
| `std-bench` | mesures d'É4 (10) | consignées dans le CHANGELOG |

**Tâches**

1. Hôte : `xtask silex-run` (le `runner` de Cargo) : emballe le binaire
   de test et ses arguments dans l'image de démarrage ou le disque de
   données, démarre QEMU, relit la sortie de `libtest` sur la console,
   rend le code de sortie ; tests de l'hôte avec un faux QEMU. (0.5.1)
2. `libtest` sur Silex : `IsTerminal` faux hors `term`, capture de sortie
   interne, `RUST_TEST_THREADS` = parallélisme d'É4 (7) ; un premier test
   `#[test]` et un `#[should_panic]` passent. (0.5.2)
3. ∥ `coretests` et `alloctests` ; triage des échecs : défaut de Silex
   (corrigé) ou exclusion justifiée. (0.5.3)
4. ∥ Sélection de `std` ; même triage. (0.5.4)
5. ∥ Crates vendues ; inventaire `cfg(unix)`/`cfg(windows)` (R3 d'É4) ;
   correctifs locaux. (0.5.5)
6. Exécution de toute la sélection sous `-smp 1`, `-smp 4`, `-smp 8`, KVM
   et TCG ; durée totale consignée (cible : < 15 min avec 8 machines QEMU
   en parallèle sur l'hôte). (0.5.6)
7. Manuel (développeur : tester pour Silex), conception, `xtask check`
   étendu, version 0.6.0.

**Multi-fils** : l'exécuteur lance jusqu'à `SILEX_TEST_JOBS` machines
QEMU à la fois (déjà une variable de `xtask test`), une par binaire de
test ; dans chaque machine, `libtest` exécute ses tests en parallèle.
