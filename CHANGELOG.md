# Changelog

## 0.2.0 — 2026-12-16 · « Bonjour depuis std »

Jalon 4.1 par la voie légère : la cible `x86_64-unknown-silex` et une `std` minimale. Un programme Rust ordinaire, construit sur l'hôte, tourne sur Basalte sous QEMU.

- Cible décrite en JSON (`toolchain/x86_64-unknown-silex.json`) : exécutables statiques indépendants de la position, segments alignés sur la page, `panic = abort`, éditeur `rust-lld` ; `scripts/cible.sh` compare ce que `rustc` en lit au fichier attendu (un champ changé fait échouer l'essai).
- `core`, `alloc` et `std` reconstruites sans reconstruire `rustc` : `scripts/std.sh` copie `library/` de la chaîne stable épinglée (1.96.0, `rust-src`), applique la série `toolchain/patches/` (cinq correctifs : amorçage et sortie, tas, `stdout`/`stderr`, aléa, environnement vide) et construit par `-Zbuild-std`, `RUSTC_BOOTSTRAP=1` limité à cette commande ; copie refaite seulement quand la série ou la chaîne change ; aucun chemin de la machine de construction dans les binaires. Ni `libc` ni C (`compiler_builtins` fournit `memcpy` et ses voisines). Reconstruction complète de `rustc` au jalon 5.1.
- `sys/pal/silex` : `_start` → lecture du bloc de départ → `main` → `exit` avec son code ; `abort` sort avec `EXIT_PANIC`. `println!` et `eprintln!` vont au journal du noyau, une ligne par appel, coupées à 120 octets. Le reste rend `Unsupported` ou est vide ; liste dans la conception (É4, 9.2).
- Nouvelle crate `silex-rt-std`, seule porte de `std` vers Silex : départ, journal, tas (`basalte-heap`, 1 Gio d'adresses), sortie, aléa ; chaque appel au noyau documenté avec la capacité qu'il emploie, aucune panique sur une réponse du noyau ; découpe des lignes essayée sur l'hôte et sous Miri.
- Exigences amont : A3 (`PT_TLS`) et A8 (`rustc-dep-of-std`) manquent dans Basalte ; A8 contourné par un correctif appliqué à une copie de Basalte (`toolchain/amont/`), A3 reporte fils et `thread_local!` natif ; état et demandes dans `docs/exigences-amont.md`.
- Preuves : scénario `std-hello` (`println!`, `Vec`, `String`, appels non pris en charge vérifiés, fin avec 0) et `std-panique` (message de panique au journal, puis `abort`), dans une image de Basalte `ceb59d2` démarrée sous QEMU, avec et sans KVM (`scripts/scenario.sh`).
- Porte de qualité `scripts/porte.sh` : format, clippy de l'hôte et de la cible, essais, Miri, cible, exécutables vérifiés (pas de symbole indéfini, ni `PT_TLS` ni `PT_INTERP`), scénarios, dossiers de construction sous 10 Gio.
- README, conception de l'étape 4 (voie légère, 9.1 ; non pris en charge, 9.2), plan 4.1, `NOTICE` (licence de Rust pour la série de correctifs) à jour.

## 0.1.1 — 2026-12-11 · « Chez silex-forge »

Les dépôts de Silex et de ses pierres sont transférés du compte `yrbane` à l'organisation GitHub `silex-forge`.

- README : le dépôt Silex est cité sous `silex-forge/silex` (les anciennes adresses redirigent).
- Aucun changement de contenu technique ; pas de code, pas de test à lancer (le dépôt n'a pas de porte de qualité).

## 0.1.0 — 2026-12-09 · « Conception et plans »

- Création de Pyrite, le compilateur Rust du système Silex (bibliothèque standard, `rustc`, éditeur de liens, assembleur, outil de construction). Aucun code : conception, étude et plans.
- Stratégie décidée : `rustc` construit sur l'hôte pour la cible `x86_64-unknown-silex`, lié statiquement, Cranelift pour seul générateur de code ; éditeur de liens `wild` ; assembleur maison `silex-as` ; macros procédurales chacune dans un processus séparé sans aucune capacité ; outil de construction maison `sbuild` plutôt que `cargo`. Voie « LLVM natif » écartée (une `libc` et des millions de lignes de C++). Coût accepté : code moins optimisé sur Silex, `panic = unwind` expérimental pour ce que Cranelift compile, contrôle par désassemblage que le noyau ne touche aucun registre XMM.
- Conceptions des étapes 4 (bibliothèque standard) et 5 (compilateur), reprises du dépôt Silex et mises à jour avec ces décisions : plus de chargeur dynamique `rt::dl` ni de correctif de `libloading`, `sbuild` décidé et non plus repli, raison de `panic = unwind` revue, noyau compilé par Cranelift sous `check-codegen` (risque R7), ce que compare la preuve de reproductibilité dit en clair, jalons renumérotés en versions de Pyrite (4.N → 0.(1+N).0, 5.N → 0.(6+N).0).
- `docs/design/questions-ouvertes.md` : six questions tranchées par la stratégie (Q3, Q7, Q8, Q9, Q15, Q16) et douze restées ouvertes, chacune avec sa recommandation (dont Q17, partage du code entre Pyrite et Silex, et Q18, seuil du point de décision de 5.1).
- `docs/etude/faisabilite.md` : étude de faisabilité sourcée (portage de `std`, hébergement de `rustc`, Cranelift, `wild`, macros procédurales, `cargo`, comparaison des stratégies).
- `docs/plans/` : un plan par jalon (4.1 à 4.5, 5.1 à 5.7) et les règles communes de chaque étape.
- `docs/exigences-amont.md` : ce que Basalte et les étapes 2 et 3 de Silex doivent fournir (A1 à A15), avec le jalon où l'ajouter.
- README, licences MIT et Apache-2.0, `NOTICE`, fichier `VERSION`.
