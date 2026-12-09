# Questions ouvertes de la conception

Date : 2026-12-09 · Issues de la relecture des conceptions des étapes 4
et 5 (É4 = [`etape-4-bibliotheque-standard.md`](etape-4-bibliotheque-standard.md),
É5 = [`etape-5-compilateur.md`](etape-5-compilateur.md)). Les citations
« Où » renvoient aux sections de ces conceptions **dans leur version du
2026-12-08**, avant la mise à jour du 2026-12-09 ; les chemins `lib/…`,
`boot/`, `rust-toolchain.toml` désignent le dépôt Silex ; « É3 » est la
conception de l'étape 3 (dépôt Silex). Les numéros d'origine sont gardés
(les plans y renvoient). Chaque entrée : où, le problème, la
recommandation. Ordre : du plus coûteux au moins coûteux si on le laisse.

## Tranchées par les décisions du 2026-12-09

Stratégie décidée : `rustc` construit sur l'hôte pour la cible Silex,
lié statiquement, Cranelift seul ; `wild` ; assembleur maison
(`silex-as`) ; macros procédurales en processus sans capacité ; outil de
construction maison (`sbuild`) ; voie « LLVM natif » écartée. Les
recommandations suivantes sont adoptées et écrites dans les conceptions :

| N° | Sujet | Décision | Où c'est écrit |
|---|---|---|---|
| Q3 | Chargeur dynamique des macros procédurales | `rt::dl` et le correctif de `libloading` supprimés ; une macro = un exécutable statique dans un processus sans capacité, pont `proc_macro` par tuyaux ; É4 : « aucun chargement dynamique » | É5, 2, 3, 4, 6, 9 ; É4, 2 |
| Q7 | `cargo` « hors ligne » par correctifs | `sbuild` est la décision, pas le repli ; `cargo` n'est pas porté | É5, 2, 4, 5, 6 |
| Q8 | `panic = unwind` et Cranelift | `panic = unwind` reste le défaut de la cible (programmes construits par LLVM sur l'hôte, `rustc` compris) ; sur Silex, `panic=abort` accepté, déroulement expérimental essayé en 5.5, sinon un processus par test `#[should_panic]` | É4, 5 et R4 ; É5, 7.4 |
| Q9 | Le noyau compilé par Cranelift | `xtask check-codegen` (aucune instruction MMX/SSE/AVX, aucun accès sous `rsp` dans un gestionnaire d'interruption) dès 5.1 ; échec → correctif de cg_clif ou preuve 5.6 limitée à l'espace utilisateur, sur décision du propriétaire | É5, 7.4, R7 |
| Q15 | Reproductibilité : ce qui est comparé | image de preuve (Cranelift) identique au bit près ; image livrée (LLVM) construite sur l'hôte | É5, 1, 7.3 |
| Q16 | Repli de 5.1 et « LLVM natif » | écartée (une `libc` et des millions de lignes de C++), pas un repli ; le repli reste l'ordre B de Silex | É5, 2, 11 ; É4, 2 |

## Restées ouvertes

### Q1 — Emplacement de la couche plateforme

- **Où** : É4, 3 (schéma) « `library/std/src/sys/pal/silex` » ; É4, 9
  (route B) « `library/std/src/sys/pal/silex` — emplacement dans l'arbre de
  `std` à vérifier pour la version épinglée ».
- **Problème** : @1.96.0, `pal/` ne garde que l'amorçage ; chaque fonction
  a son dossier (`sys/fs/`, `sys/thread/`, `sys/process/`…) avec un fichier
  par plate-forme ([`faisabilite.md`](../etude/faisabilite.md), 1.2). La série de correctifs sera
  éparpillée dans ~12 dossiers, et la mesure R1 d'É4 (« au-delà du module
  `sys/pal/silex` ») n'a plus d'objet.
- **Recommandation** : écrire « un fichier `silex.rs` par module de
  `library/std/src/sys/`, plus `sys/pal/silex/mod.rs` » ; R1 mesure les
  lignes **hors** `sys/**/silex.rs`.

### Q2 — Route C (amont) et dépôt privé

- **Où** : É4, 9 : « C. Faire accepter la cible en amont (niveau 3) … à
  faire plus tard » ; É5, 5 : « l'intégration continue une fois le dépôt
  publié, après l'étape 6 ».
- **Problème** : une dépendance de `std` en amont vient de crates.io
  (précédents `moto-rt`, `hermit-abi`) ; il faut publier la couche de `rt`
  utilisée par `std`, donc rendre public au moins ce morceau avant l'étape 6.
- **Recommandation** : route B jusqu'à la publication du dépôt ; dès 4.1,
  isoler ce que `std` importe de `rt` dans une seule crate publiable
  (`silex-rt-std`, sans dépendance, licence du projet) pour que la route C
  soit un dépôt de correctif et une publication, rien de plus.

### Q4 — Ce qu'un enfant reçoit de l'espace de noms

- **Où** : É4, 4 (ligne `process`) « l'enfant reçoit l'espace de noms du
  parent seulement si `CommandExt::namespace` le dit (par défaut :
  `/config`, `/cache`, `/data` du parent et rien d'autre) » ; É4, 5
  « les outils de construction (étape 5) doivent nommer ce qu'ils
  passent » ; É5, 3 « `cargo` ── lance (silex-spawn, mêmes préfixes) » ;
  É3, 9.3 « deux processus qui reçoivent `data` ont deux dossiers
  différents ».
- **Problème** : (1) `rustc` lance l'éditeur de liens, `cargo`/`sbuild`
  lancent `rustc` et les `build.rs` par `std::process::Command` **sans**
  `CommandExt` : avec la règle d'É4, `wild` ne voit pas `/target` ; il
  faudrait corriger chaque outil tiers. (2) Donner par défaut le `/data` du
  parent à n'importe quel enfant contredit l'isolement par application
  d'É3 (9.3, 9.6) : un programme lancé par une application lit ses données.
- **Recommandation** : un drapeau « espace de noms héritable » dans le
  bloc de démarrage, posé par le lanceur (shell `run --ns … --inherit`,
  manifeste `org.silex.toolchain`). Drapeau posé : `Command` donne par
  défaut tout l'espace de noms du parent (jamais plus ; le drapeau est
  hérité). Drapeau absent (cas des applications) : l'enfant ne reçoit que
  ses entrées et sorties ; tout préfixe passe par `CommandExt::namespace`.
  À fixer au jalon 3.1 (format versionné du bloc).

### Q5 — Pile de 256 Mio « prise à la demande »

- **Où** : É5, 4 « fil principal de `rustc` lancé avec **256 Mio** de pile
  réservée (pages prises à la demande) » ; conception d'ensemble,
  décision 12 « trames prises à la première utilisation, **débitées à la
  création** … (cargo -j 8 : 2 Gio de piles) ; accepté ».
- **Problème** : la réservation coûte 256 Mio de quota par `rustc` ; et la
  prémisse (« sur une plate-forme inconnue, pas de croissance ») tombe :
  `psm` a son assembleur x86-64 pour tout OS non Windows, `stacker` a un
  repli explicite pour `hermit`/`motor`/`wasm32` ; Motor OS a un fork
  « allocation-based stack guard » ([`faisabilite.md`](../etude/faisabilite.md), 3.1).
- **Recommandation** : porter `stacker` (correctif local de quelques
  lignes) ; pile du fil principal de `rustc` 8 Mio + page de garde ; retirer
  les 256 Mio d'É5.

### Q6 — Le chargeur UEFI construit par `wild`

- **Où** : É5, 7.1 « le chargeur (`x86_64-unknown-uefi` → par
  `silex-pe`) » ; É5, 4 « `wild` produit de l'ELF (à vérifier) ;
  **décision : `silex-pe`**, conversion ELF → PE32+ … utilisée **aussi sur
  l'hôte** ».
- **Problème** : la cible `x86_64-unknown-uefi` produit des objets COFF
  (base « windows », éditeur de liens `lld-link`) que `wild`, éditeur ELF,
  ne lit pas (non sourcé pour `wild` ; COFF pour la cible : commentaire de
  `x86_64_unknown_uefi.rs` @1.96.0). Pour passer par `silex-pe`, le
  chargeur doit être compilé pour une **cible ELF** (par exemple
  `x86_64-unknown-none` avec `relocation-model=pic`) — et la crate `uefi`
  0.42 (dépendance de `boot/`) doit le supporter (`cfg(target_os = "uefi")`
  à vérifier).
- **Recommandation** : décider en 5.1 : chargeur compilé pour
  `x86_64-unknown-none` (PIC) + `silex-pe`, **sur l'hôte aussi**, ce qui
  supprime la cible `x86_64-unknown-uefi` de `rust-toolchain.toml` ; essai
  de démarrage OVMF avant toute autre tâche de 5.1.

### Q10 — « Rien de nouveau » demandé au noyau

- **Où** : É5, 8 « Rien de nouveau … reste à vérifier au jalon 1.5 : des
  espaces d'adressage de plusieurs Gio par processus ».
- **Problème** : 1.5 est livré (0.5.0) ; le code borne à 4 096
  projections, chacune ≤ 2 Mio par appel, une par tranche de 2 Mio → au
  plus 8 Gio, moins la fragmentation (exigence amont A2).
- **Recommandation** : inscrire la fusion des projections contiguës au
  jalon 1.8, avec un scénario « 7 Gio dans un processus » ; corriger É5, 8.

### Q11 — Version épinglée et `wild`

- **Où** : É4, 9 « version stable épinglée (aujourd'hui 1.96.0) » ; É5, 2
  « `wild` (MIT / Apache-2.0 — à vérifier) ».
- **Problème** : la stable est 1.100.1 (2026-11-27, API des versions de
  `rust-lang/rust`) ; `wild` 0.11.0 exige `rust-version = "1.99.0"`. Une
  série de correctifs posée sur 1.96 devra être rebasée avant même 4.1.
- **Recommandation** : ré-épingler sur la stable courante **au début de
  4.1**, puis geler jusqu'à la fin de 5.7 (une seule montée, mesurée) ;
  choisir alors la dernière version de `wild` compatible. Licence de `wild` :
  MIT OR Apache-2.0 (vérifié, `Cargo.toml`).

### Q12 — `jobserver` « client seul »

- **Où** : É5, 4 « la crate `jobserver` reçoit une implémentation Silex
  « client seul » qui rend N jetons locaux ».
- **Problème** : la crate compile déjà `wasm.rs` pour tout OS ni Unix ni
  Windows (`src/lib.rs` de `jobserver-rs`) ; écrire une implémentation est
  peut-être inutile.
- **Recommandation** : vérifier en 5.1 le comportement de `wasm.rs` ; pas de
  correctif s'il suffit.

### Q13 — Disposition de l'espace d'adressage

- **Où** : É4, 4 (allocation) « région réservée portée de 1 Gio à 64 Gio
  d'adresses virtuelles » ; `lib/uspace/src/lib.rs` : `IMAGE_RANGE` 4–64 Gio,
  `STACK_RANGE` 64–128 Gio (pour `init`).
- **Problème** : rien ne dit où vivent le tas de 64 Gio, les piles de N fils
  et l'image d'un programme `std` ; le placement aléatoire doit tenir
  ensemble sans chevauchement.
- **Recommandation** : une table de disposition dans le plan 3.1 (image,
  tas, piles, blocs TLS, bloc de démarrage), reprise par É4.

### Q14 — Message `stack overflow`

- **Où** : É4, 4 (ligne `thread`) « message `stack overflow` du
  gestionnaire si détectable — à vérifier ».
- **Problème** : sans signaux, la faute tue le processus avant qu'il écrive
  quoi que ce soit ; le message ne peut venir que du parent.
- **Recommandation** : `process_status` rend l'adresse fautive (exigence amont A9) ; le
  shell écrit « a dépassé sa pile » si elle tombe dans une page de garde ;
  `std` n'essaie rien.

### Q17 — Partage du code entre Pyrite et Silex

- **Où** : plans des étapes 4 et 5 : `xtask toolchain build`, `xtask
  check-codegen`, scénarios QEMU, crates de `rt`, `edit`.
- **Problème** : les plans ont été écrits pour le seul dépôt Silex. Pyrite
  est désormais un projet à part ; rien ne dit encore où vivent la série
  de correctifs de `rust-lang/rust`, les outils (`silex-as`, `sbuild`,
  `silex-pe`, `repro-diff`), l'éditeur `edit`, ni comment Silex consomme
  la chaîne construite.
- **Recommandation** : Pyrite tient la série de correctifs
  (`toolchain/patches/`), les outils de la chaîne et leurs tests de
  l'hôte, et produit une chaîne versionnée ; Silex garde `rt` (dont la
  crate publiable de Q2), `xtask`, les scénarios QEMU et `edit`
  (application du terminal, pas un outil de la chaîne) ; `silex-pe` et
  `check-codegen` restent dans `xtask` de Silex, qui construit le noyau et
  le chargeur. Contrat entre les deux : une version de Pyrite épinglée
  par Silex, comme `rust-toolchain.toml` aujourd'hui. À fixer avant la
  première tâche de 4.1.

### Q18 — Seuil du point de décision de 5.1

- **Où** : [`faisabilite.md`](../etude/faisabilite.md), 4.3, point 4 :
  « en moins de N jours de travail (à fixer) » ; É5, 11.
- **Problème** : sans seuil, le repli vers l'ordre B n'est jamais
  déclenché et l'étape 5 peut s'enliser dans le correctif de `rustc`.
- **Recommandation** : fixer le seuil au début de 5.1, en jours de
  travail et en lignes de correctifs (par exemple : `rustc` statique sans
  LLVM qui affiche `rustc -vV` sur Silex), et consigner la décision dans
  le CHANGELOG du jalon.
