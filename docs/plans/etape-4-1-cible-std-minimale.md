# Jalon 4.1 — cible, chaîne reconstruite, `std` minimale (0.2.0)

Plan du jalon 4.1 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**Livré en 0.2.0 (2026-12-16), par la voie légère** (conception d'É4,
9.1) : cible en JSON et essai de sa lecture par `rustc`
(`scripts/cible.sh`), série `toolchain/patches/` sur `library/` de 1.96.0
construite par `-Zbuild-std` (`scripts/std.sh`, sans `xtask toolchain` ni
cache de `rustc`, puisque `rustc` n'est pas reconstruit), `sys/pal/silex`
(`_start` → départ → `main` → `exit`, `abort`), tas, `stdout`/`stderr`
vers le journal, environnement vide, aléa par `rdrand`. Scénarios
`std-hello` et `std-panique` sous QEMU, avec et sans KVM
(`scripts/scenario.sh`). **Non livré**, faute de prérequis amont :
`std-tls` et les tâches 4 et 5 (A3, `PT_TLS`, dépôt Basalte), tâche 6
(bloc de démarrage et `silex-spawn`, jalon 3.1 de Silex), `std-alloc`
sur 4 fils (fils). Les crates de `rt` en `rustc-dep-of-std` (A8) sont
contournées par un correctif appliqué à une copie de Basalte. Mesures
(tâche 7) : `std-hello` fait 145 Kio non dépouillé (148 064 octets, mesuré par la porte) (cible < 400 Kio) ;
temps lancement → `main` non mesuré.

**Prouve** : la route B d'É4 (9) fonctionne de bout en bout ; un `fn main`
avec `println!` et `thread_local!` tourne sur Silex ; la série de
correctifs est mesurable et mise en cache.

**Prérequis amont** : A3 (`PT_TLS` accepté par `silex-elf`), A8 (crates
de `rt` compilables en `rustc-dep-of-std`), 3.1 livré (bloc de démarrage,
`silex-spawn`).

**Preuves** :

| Scénario | Ce qu'il prouve | Échec d'une mise en œuvre fausse |
|---|---|---|
| `std-hello` | `std: hello from std`, code 0 ; `rustc -vV` de la chaîne liée montre la version 1.96.0 et le commit de la série | ligne absente ; code ≠ 0 |
| `std-tls` | 4 fils, chacun lit sa propre valeur `thread_local!` (mot de 64 bits distinct par fil) et un `#[thread_local]` initialisé par `.tdata` | deux fils lisent la même valeur ; valeur initiale fausse si `.tdata` mal copié |
| `std-alloc` | 10⁶ allocations de tailles aléatoires (graine fixe) sur 4 fils, somme vérifiée ; `handle_alloc_error` → code `OUT_OF_MEMORY` sous quota de 8 Mio | somme fausse ; code ≠ `OUT_OF_MEMORY` |
| hôte | `xtask toolchain build` deux fois → seconde fois servie par le cache (temps < 5 s) | reconstruction |

**Tâches**

1. Test hôte de `xtask toolchain` (application de la série sur une copie
   vierge, refus d'une série qui ne s'applique pas, empreinte stable) ;
   puis `xtask toolchain build` et le cache. (0.1.1)
2. Cible intégrée `x86_64_unknown_silex.rs` (modèle :
   `x86_64_unknown_motor.rs`) + test de `rustc` (`tests/ui` ou
   `--print target-spec-json` comparé à un fichier attendu) ;
   `panic = abort` provisoire. (0.1.2)
3. ∥ `sys/pal/silex` : point d'entrée `_start` → `rt` → `main`, `exit`,
   `abort_internal` ; `sys/alloc/silex.rs` sur le tas de `rt` ;
   `sys/stdio/silex.rs` (`stdout`/`stderr` → `term` ou `log`). Test :
   `std-hello`. (0.1.3)
4. ∥ `silex-elf` : accepter `PT_TLS` (taille, alignement ≤ 4 Kio,
   `.tdata` dans un segment) — tests de l'hôte et Miri d'abord (fichiers
   ELF fabriqués : TLS trop aligné refusé, `p_memsz < p_filesz` refusé) ;
   bloc TLS par fil préparé par `silex-spawn` (fil principal) et par `rt`
   (autres fils), variante x86-64 « TLS variant II » : le pointeur de fil
   en `fs:0` pointe sur lui-même. (0.1.4)
5. `sys/thread/silex.rs` minimal (`spawn`, `join` par notification de
   fin) + `thread_local` natif + destructeurs (`guard` : appel à la sortie
   du fil par `rt`). Test : `std-tls` sous `-smp 1/4`. (0.1.5)
6. `sys/args`, `sys/env` (lecture seule ici) sur le bloc de démarrage ;
   test `std-hello` étendu (`args().count()`). (0.1.6)
7. `std-alloc` ; mesure de la taille de « bonjour » et du temps
   lancement → `main` (cibles d'É4, 10) consignées. (0.1.7)
8. Manuel (développeur : construire pour Silex ; référence : cible),
   `docs/dependencies.md` (chaîne reconstruite), README, version 0.2.0.

**Multi-fils** : tas de `rt` à caches par fil introduit ici derrière le
même `GlobalAlloc` ; test `loom` des caches sur l'hôte avant la tâche 3.
