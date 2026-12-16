# Jalon 4.5 — exécuteur de tests, `coretests`/`alloctests`/`std`, crates ordinaires (0.6.0)

Plan du jalon 4.5 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**État (0.6.0, livré en partie, en une version)** : l'exécuteur
(`scripts/silex-run.sh`, `runner` de Cargo, au lieu d'un `xtask
silex-run` : Pyrite n'a pas de `xtask`), `libtest` sur Silex
(`#[test]`, `#[should_panic]`, `#[ignore]`, filtres, code 101 d'un
échec), la comparaison hôte = Silex essai par essai
(`scripts/essais.sh`) pour `exemples/essais-std` et trois crates
ordinaires de crates.io (`smallvec` 63 essais, `either` 8, `fnv` 1),
avec et sans KVM, dans la porte. Un défaut de `std` trouvé par ces
essais et corrigé : `Path::is_absolute` était faux pour tout chemin
(correctif 0012). Écarts :

- `coretests`, `alloctests` et les essais de `library/std` (tâches 3
  et 4) ne sont pas encore lancés ; pas de `toolchain/test-exclusions.toml`
  (aucune exclusion à ce jour) ;
- `regex`, `serde_json`, `memchr`, `hashbrown` non essayées : leurs
  essais tirent des dépendances lourdes (`quickcheck`, `rand`,
  `criterion`…) dont certaines doivent connaître Silex (`getrandom`) ;
  `memchr` est à reprendre avec elles ;
- la sortie passe par le journal du noyau (2 Kio par seconde, lignes de
  120 octets au plus) : le lanceur la cadence, un nom d'essai de plus de
  120 octets serait coupé ;
- une machine QEMU par exécutable, l'une après l'autre (pas de
  `SILEX_TEST_JOBS`) ; `-smp 4` et `-smp 8` non essayés (Basalte 0.13.0
  donne 1 cœur aux fils) ; essais de documentation non lancés.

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
