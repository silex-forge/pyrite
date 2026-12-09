# Jalon 4.5 — exécuteur de tests, `coretests`/`alloctests`/`std`, crates ordinaires (0.6.0)

Plan du jalon 4.5 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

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
