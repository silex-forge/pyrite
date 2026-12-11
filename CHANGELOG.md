# Changelog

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
