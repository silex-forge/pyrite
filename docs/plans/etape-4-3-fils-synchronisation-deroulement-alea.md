# Jalon 4.3 — fils, synchronisation, déroulement, aléa (0.4.0)

Plan du jalon 4.3 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**État (0.4.0, livré en une version)** : fils (places avec page de garde,
variables locales natives, tampon de messages par fil), verrous *futex*,
`park`, déroulement (`unwinding`, `fde-custom`), clés de `HashMap` sur
`rdrand`. Scénarios livrés : `std-fils` (1 et 4 cœurs, avec et sans
KVM ; il tient lieu de `std-sync` et de `std-rand` : clés différentes
d'un fil à l'autre), `std-unwind`, `std-pile`. Écarts : `std-stack` sans
la ligne de débordement (A19) ; `std-futex-cost` sans compteur d'appels
(Basalte n'en donne pas au processus) : le `Mutex` non contesté est
mesuré (13 ns sous KVM) et ne fait aucun appel par construction (variante
*futex* de `std`) ; `available_parallelism` attend A18 ; mesures à 8 fils
contestés reportées au jalon 4.5.

**Prouve** : les primitives de `std` sont celles de la variante *futex*,
sans appel système hors contention ; `panic = unwind` fonctionne
(`catch_unwind`, destructeurs exécutés pendant le déroulement).

**Prérequis amont** : 1.8 (plusieurs cœurs) pour les mesures `-smp 8`.

**Preuves** : scénario `std-sync` d'É4 (11), plus :

| Ajout | Ce qu'il prouve | Échec |
|---|---|---|
| `std-unwind` | panique dans un fil, `join` → `Err` ; destructeur d'un objet sur la pile exécuté (compteur atomique) ; panique dans un destructeur pendant un déroulement → abandon avec code `PANIC` | compteur à 0 ; blocage |
| `std-stack` | récursion infinie dans un fil → ligne `thread '<nom>' has overflowed its stack` puis code `FAULT` ou `PANIC` documenté | faute muette |
| `std-futex-cost` | 10⁷ `lock/unlock` non contestés sans **aucun** appel système (compteur d'appels de `process_status` ou statistique du noyau inchangé) | appel système par verrou |
| `std-rand` | deux lancements → graines de `HashMap` différentes ; sans `RDRAND` (`-cpu` sans `rdrand`) → `getrandom` rend `Unsupported` | graines égales |

**Tâches**

1. Hôte : `sys/pal/silex/futex.rs` (conversion durée → échéance absolue,
   `WouldBlock` → `true`, réveil de tous en boucle sur `FUTEX_STEP`) —
   tests de l'hôte avec un faux noyau ; modèles `silex-interleave` de
   `Mutex` et `Condvar` (perte de réveil = variante volontairement fausse
   qui doit être rejetée). (0.3.1)
2. Ajout de `target_os = "silex"` aux `cfg_select!` de `sys/sync/{mutex,
   condvar, rwlock, once, thread_parking}` ; `std-sync`. (0.3.2)
3. ∥ `thread::park`/`unpark`, noms de fils, `available_parallelism`
   (masque N14 et part de processeur, formule d'É4 7). (0.3.3)
4. ∥ Déroulement : crate `unwinding` (`fde-custom`), recherche
   `PT_GNU_EH_FRAME` notée par `silex-spawn` ; passage de la cible à
   `panic_strategy = Unwind` ; `std-unwind`. (0.3.4)
5. ∥ Pile : page de garde et message de débordement (faute sur la page
   de garde rapportée au processus ; `rt` reconnaît l'adresse) ;
   `std-stack`. (0.3.5)
6. ∥ `sys/random/silex.rs` ; `std-rand`. (0.3.6)
7. Mesures `Mutex` (< 50 ns non contesté ; 8 fils contestés consignés),
   `std-futex-cost`. (0.3.7)
8. Manuel, conception, version 0.4.0.
