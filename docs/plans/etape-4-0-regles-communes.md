# Étape 4 — plans des jalons (bibliothèque standard)

Date : 2026-12-09 · Statut : plan, aucun code · Conception :
[`../design/etape-4-bibliotheque-standard.md`](../design/etape-4-bibliotheque-standard.md)
(« É4 ») · Étude : [`../etude/faisabilite.md`](../etude/faisabilite.md) ·
Questions ouvertes (Q1…) : [`../design/questions-ouvertes.md`](../design/questions-ouvertes.md)
· Exigences amont (A1…) : [`../exigences-amont.md`](../exigences-amont.md)
· Modèle de forme : les plans de jalons du dépôt Silex
(`docs/plans/2026-12-08-silex-jalon-1.6-messages.md`).

Les chemins `lib/…`, `user/…`, `xtask`, `boot/` et les scénarios QEMU
désignent le dépôt Silex ; voir Q17 pour le partage du code entre Silex
et Pyrite.

Un fichier par jalon :
[4.1](etape-4-1-cible-std-minimale.md) ·
[4.2](etape-4-2-fichiers-environnement-temps.md) ·
[4.3](etape-4-3-fils-synchronisation-deroulement-alea.md) ·
[4.4](etape-4-4-processus-tuyaux-os-silex.md) ·
[4.5](etape-4-5-tests-crates-ordinaires.md).

Numérotation (versions de Pyrite) : le jalon 4.N livre 0.(1+N).0 ; la
tâche k du jalon 4.N livre 0.N.k, la dernière tâche livre 0.(1+N).0.

## Règles communes à tous les jalons

- **Tests d'abord** : chaque tâche commence par le test qui échoue (hôte,
  Miri, ou scénario QEMU), puis le code, puis le test vert.
- **Deux sortes de tests** :
  1. *hôte* : logique pure de la couche Silex (`sys/**/silex.rs` reste
     mince ; la logique — résolution de chemins, codage du bloc de
     démarrage, conversion d'erreurs, anneaux — vit dans des crates de
     `rt` testables sur l'hôte, Miri, `loom`/`silex-interleave`) ;
  2. *Silex* : binaires de test construits pour `x86_64-unknown-silex` et
     exécutés sous QEMU par un **exécuteur** (`runner` de Cargo → `xtask
     silex-run`), avec et sans KVM, `-smp 1`, `-smp 4`, `-smp 8` là où il y
     a des fils.
- **Série de correctifs** : `toolchain/patches/NNNN-*.patch` sur
  l'étiquette `1.96.0` ; `xtask toolchain build` applique, construit par
  `x.py`, met en cache par empreinte (série + `bootstrap.toml`) ; `xtask
  toolchain stat` compte les lignes **hors** `library/std/src/sys/**/silex.rs`
  (seuil d'alerte d'É4 R1 : quelques milliers).
- **Emplacements @1.96.0** (voir [`faisabilite.md`](../etude/faisabilite.md) 1.2 ; version à ré-épingler, Q11) : un fichier
  `silex.rs` par module de `library/std/src/sys/{alloc,args,env,fs,io,
  pipe,process,random,stdio,thread,time}`, sélection des variantes
  génériques (`sync/*/futex`, `thread_local/native`, `os_str/bytes`,
  `path/unix`) par ajout de `target_os = "silex"` aux `cfg_select!`, et
  `sys/pal/silex/mod.rs` (amorçage, `init`, `abort_internal`, `futex`).
- **Travail en parallèle** : les groupes marqués ∥ peuvent être confiés à
  des agents distincts sur des arbres de travail séparés ; ils ne touchent
  pas les mêmes fichiers de la série.

## Laissé hors de l'étape 4

- Pousser la cible et `std` en amont (route C) : après publication du
  dépôt (Q2).
- `backtrace` symbolisée (`gimli`).
- `std::net` (étape 7).
