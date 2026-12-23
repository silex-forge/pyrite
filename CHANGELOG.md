# Changelog

## 0.20.0 — 2026-12-23 · « Des cadres de pile partagés »

- **R9, correctif compilateur 0007** (`0007-cadres-partages.patch`, `storage.rs` dans cg_clif) : les variables locales hors SSA dont le stockage n'est jamais vivant au même moment (`StorageLive` .. `StorageDead` du MIR, flot « peut-être vivant », arêtes de déroulement comprises) partagent un emplacement de pile, comme LLVM colore les siens. Coloriage glouton déterministe (taille puis numéro de variable) : la disposition ne dépend que du MIR. Arguments, place de retour, variables sans marqueur, de taille nulle ou alignées au-delà de 16 octets gardent leur emplacement.
- Mesures sur le noyau de Basalte 0.29.0 construit par Cranelift : cadres de pile 493 160 → 374 728 octets (−24 %), `refill_groups` 20 904 → 10 520, `objects::init` 10 904 → 6 296, plus grand cadre 20 904 → 16 680, texte −2 % ; pile employée sur un cœur secondaire 36 384 → 19 472 octets. Démarrage avec KVM sur 1 et 4 cœurs, deux constructions identiques, 0 instruction refusée. Les essais de `silex-as`, `toolchain/controle` et `wild` compilés par ce Cranelift passent en debug et en release.
- **`cadres` corrigé** : il s'arrêtait au saut de la boucle de sondes de Cranelift (`mov r11, rsp ; sub r11, N ; … ; jne`) et lisait 4 104 octets pour un cadre de 20 904 ; il suit désormais la boucle (essai `boucle_de_sondes_comptee_une_fois`). Les cadres de Cranelift de la 0.19.0 étaient donc sous-estimés.
- **`check-codegen` corrigé** : les constantes que Cranelift place après le code d'une fonction, lues par `[rip + d]`, ne sont plus décodées comme des instructions (un `faddp` fantôme dans `trap::self_test` après R9). Deux passes ; seuls les octets que la fonction lit elle-même par `[rip + d]`, après l'instruction qui les lit, sont sautés (essais : constante lue sautée, mêmes octets non lus encore refusés) ; un exécutable de l'hôte construit par LLVM garde ses 6 236 refus.
- **memchr rouge dans la CI à 4 cœurs** (tags v0.18.0, v0.19.0, v0.19.1, push de 0.19.2) : pas un blocage, pas l'état SSE. Les essais `packedpair` (ceux sans SIMD aussi) dépassaient 60 s et la suite le délai de 600 s de `silex-run.sh`, la CI mettant même verte 7 min 30 à 4 cœurs contre une minute à un cœur. Reproduit sans KVM (4 cœurs 285 s, 1 cœur 217 s) ; localisé par échantillons du RIP de chaque cœur : attente active sur le verrou global du noyau, déclenchée par le tas de processus de Basalte (`ProcessHeap`, que la std emploie), dont les fils en attente appellent `thread_yield` en boucle. Non corrigé dans cette version : Basalte 0.33.1 (`c948fbe`, attente bornée puis sommeil par futex) a été mesurée plus lente encore et n'est pas adoptée, Basalte reste à 0.29.0 (`a204be8`). 106 passes avec KVM du filtre `packedpair` et 35 de la suite entière à 4 cœurs, sans un échec.
- **Contrôle de passage à l'échelle** (`scripts/passage-echelle.sh`, `exemples/tas-concurrent`), lancé et affiché par la porte ordinaire (donc par la CI) mais **non bloquant** : il deviendra bloquant quand le tas de Basalte aura des caches par fil (attendus en 0.34.0). Sous KVM, 4 fils qui allouent et libèrent, même travail total, ne doivent pas être plus lents sur 4 cœurs que sur un seul (médianes de trois mesures, facteur 1). Mesuré le 2026-12-23, 4 fils × 2 000 000 tours, KVM 1 cœur / 4 cœurs : Basalte 0.29.0 (`thread_yield` en boucle) 240 / 471 ms (rapport 1,96) ; Basalte 0.33.1 (futex) 346 / 1 855 ms (5,36) ; attente active seule (essai) 497 / 2 846 ms (5,73) ; glibc sur l'hôte, à arènes par fil, 260 / 160 ms (0,62). Le premier seuil (sans KVM, rapport 0,66 « sans défaut ») est abandonné : sous émulation l'attente active semblait saine, sous KVM elle est la pire. Un tas à un seul verrou reste au-dessus de 1 quel que soit son verrou. Sans KVM (CI hébergée), la mesure est affichée sans verdict. Exigence amont A28.
- **Limite** : le contrôle de passage à l'échelle reste affiché et non bloquant tant que Basalte 0.34.0 (caches par fil) n'est pas adoptée ; Basalte 0.29.0 est gardée. Sur 4 cœurs, un programme dont les fils allouent beaucoup est plus lent que sur un seul (tas de processus de Basalte à un seul verrou, appels système sous le verrou global du noyau). memchr sans KVM : 1 cœur 150 à 157 s, 4 cœurs 252 à 260 s.
- **Limite, CI** : memchr sur 4 cœurs sans KVM y a mis 7 min 30 quand il passait, au-delà des 600 s par défaut de `silex-run.sh` (rouge de 0.18.0 à 0.19.2). Délai allongé à 1 500 s pour ce seul passage : `ci.yml` pose `PYRITE_DELAI_MEMCHR_SMP4`, `scripts/essais.sh` ne le lit que pour memchr sur 4 cœurs sans KVM, et l'essai `scripts/delais.sh` (dans la porte) vérifie qu'il n'est posé ni lu nulle part ailleurs et qu'il ne dépasse pas 1 500 s. L'essai n'est pas exclu : il passe, lentement, et l'exclure cacherait le défaut. À remettre à 600 s quand Basalte aura ses caches par fil (A28).
- **Dépendances git dans `dependances.toml`** (manifeste de Grès 0.5.1, guide de Pyrite) : Grès (`gres-banc`) et Onyx (`onyx-crypto`) épinglés par `rev` et non plus par étiquette, verrous à `?rev=` (mêmes SHA), Basalte, Ardoise et Rust 1.96.0 déclarés ; `scripts/dependances.sh` construit `gres-dependances` à la révision de Grès 0.5.1 (`928c270`) et lance `verifier` en tête de la porte ordinaire (rouge sur l'arbre de 0.19.2 : deux étiquettes ; vert ici : 5 dépendances).
- `llvm-vs-clif` après R9 (noyau construit sous Silex) : cadres de pile +222 % sur LLVM (374 728 octets contre 116 424 ; +303 % en 0.19.0, sous-estimé), `objects::init` +199 %, texte +131 %, démarrage +2 %, 0 refus des deux côtés : les versions livrées restent construites par LLVM. `cadres` ne panique plus sur un `sub r, [mém]` de prologue (essai).
- Reste de R9 : les copies entre emplacements, et les plus grands cadres (`attach_grid`). Les versions livrées restent construites par LLVM.
- **Portes** : porte ordinaire verte le 2026-12-23 à 08:31 (passage à l'échelle affiché rouge, KVM 212 / 430 ms, non bloquant ; essais Rust sous Silex 461 s), porte de la chaîne verte le 2026-12-23 à 19:08 (28 scénarios, noyau construit sous Silex identique à celui de l'hôte, 0 instruction refusée, démarré sur 1 et 4 cœurs), rejouée en entier parce que le passage des étiquettes aux `rev` change les binaires de `pyrite-banc` et `sbuild`. Après elles, seuls des scripts shell ont changé (`ci.yml`, `scripts/essais.sh` sans effet hors de la variable de la CI, `scripts/delais.sh`, son étape dans `porte.sh`) : shellcheck, `scripts/delais.sh` vert et rouge sur trois altérations (valeur 1 600, variable posée ailleurs, `PYRITE_DELAI` global). La CI prouve la porte ordinaire depuis un dossier vide, sans KVM ; elle ne joue aucun scénario de la chaîne.
- Version 0.20.0 dans tous les manifestes et verrous ; README, conception (11.13, R9) et CHANGELOG à jour.

## 0.19.2 — 2026-12-22 · « Basalte 0.29.0, W^X vérifié »

- **Basalte 0.29.0** (`a204be8`, publiée) épinglé, à la place de 0.27.0. Il porte le correctif critique de 0.28.0 : W^X était contournable, une projection à la fois inscriptible et exécutable est désormais refusée (`InvalidArgument`) par `memory_map` et `memory_protect`.
- Vérifié pour Pyrite : aucun code de Pyrite ne projette de mémoire exécutable (la std projette en lecture seule l'image de démarrage, en lecture et écriture les piles des fils et les tubes) ; les programmes sont chargés par le `Loader` de Basalte, qui projette chaque segment avec les droits de l'ELF : un exécutable à segment `RWE` ne se chargerait plus. Aucun des 2 849 ELF construits sous `target` n'en porte, hors trois fichiers d'essai de LLVM.
- **W^X contrôlé** : `conformes.sh` refuse un exécutable de la cible dont un segment `LOAD` est inscriptible et exécutable ; la porte de la chaîne en fait autant pour le `rustc` de Silex. Le détecteur est essayé sur un ELF `RWE` et sur un ELF propre.
- Les scénarios qui rendent du code exécutable sous Silex passent sous Basalte 0.29.0 : lancement de programmes (`std-process`, `std-process-relais`), `rustc-silex` (macros procédurales lancées en processus, `asm!`), `sbuild-build` (scripts de construction liés par `wild` puis lancés), `kernel-on-silex`.
- Version 0.19.2 dans tous les manifestes et verrous ; README et CHANGELOG à jour.
- Portes : porte ordinaire verte (W^X compris) ; porte de la chaîne verte en une passe (6 h 56, chaîne reconstruite pour le nouveau Basalte) : `std-process` et `std-process-relais`, `rustc-silex`, `sbuild-build` avec et sans KVM, `kernel-on-silex` avec KVM sur 1 et 4 cœurs et sans KVM sur 1. La CI ne lance que la porte ordinaire, sans KVM ; les scénarios de la chaîne restent locaux.

## 0.19.1 — 2026-12-22 · « Le noyau de Cranelift sur quatre cœurs »

- **Basalte 0.27.0** (`6a7ecff`, publiée) épinglé, à la place de 0.17.2 : il porte les piles des cœurs de Basalte 0.25.0 (`de64b0c`), avec marge et page de garde (256 Kio par cœur, A27). Le noyau de Cranelift ne fait plus de double faute dans la sonde de pile de `refill_groups` (cadre de 4 104 octets, sur une pile de 16 Kio en 0.19.0) : il démarre sur 4 cœurs, « smp: 4 cpus online », environ 36 Kio employés sur chaque autre cœur.
- **`kernel-on-silex --smp <n>`** démarre le noyau construit sur les n cœurs de la construction, au lieu d'un cœur forcé ; la porte de la chaîne lance `--smp 4` avec KVM (construction, `repro`, `check-codegen` et démarrage sur 4 cœurs).
- Mesures sur le noyau de Basalte 0.27.0 construit par Cranelift sur l'hôte : `check-codegen` 189 250 instructions, 0 refusée ; `cadres` 476 296 octets en 2 319 fonctions.
- Version 0.19.1 dans tous les manifestes et verrous ; README (état, Basalte épinglé, tableau des scénarios, R9), conception 11.12 et R9, plan 5.7, exigences amont (A27) à jour.
- Taille des dossiers de construction : la porte ordinaire locale dépassait 10 Gio à cause de 3,4 Gio de caches incrémentaux accumulés au fil des sessions ; caches retirés, le contrôle reste entier (caches compris). La CI part d'un `target` vide et y mesure 4,3 à 4,4 Gio.
- Portes : porte ordinaire verte ; porte de la chaîne verte en une passe (7 h 17, chaîne reconstruite pour le nouveau Basalte), `kernel-on-silex` avec KVM sur 1 et 4 cœurs et sans KVM sur 1, noyau identique à celui de l'hôte et 0 instruction refusée à chaque fois. La CI ne lance que la porte ordinaire, sans KVM ; les scénarios de la chaîne restent locaux.

## 0.19.0 — 2026-12-19 · « Le noyau reproductible, et contrôlé »

- **`check-codegen`** (`toolchain/controle`, outil de l'hôte, le contrôle permanent décidé en 7.4 et jamais écrit) : refuse dans le code d'un noyau toute écriture de l'état étendu d'un fil (registres MMX, SSE, AVX, x87, `MXCSR`) et tout accès sous `rsp` (la cible n'a pas de zone rouge) ; permet la lecture de ces registres (autotest de Basalte), la sauvegarde et la restauration de l'état (`xsave`…), et l'`asm!` écrit à la main nommé dans `permis-basalte.txt` (`features::init`). Saute les tables de sauts que Cranelift met dans le texte. Noyau de LLVM et noyau de Cranelift construit sous Silex : 0 refusée ; témoin, un exécutable de l'hôte : 1 890. Lancé par la porte ordinaire (noyau de LLVM) et par `kernel-on-silex`.
- **`repro`** : `kernel-on-silex` construit aussi le noyau sur l'hôte par la même chaîne (`rustc` de l'hôte avec Cranelift, `sbuild`, `wild`, `silex-as`, chemins renommés en ceux de Silex) et exige qu'il soit identique à l'octet à celui construit sous Silex : il l'est. Outil `repro-diff` : sinon, chaque différence nommée (en-tête, segments, sections et premier octet différent avec son symbole, symboles, relocations).
- **Correctif compilateur 0004** : le `rustc` de l'hôte assemble `global_asm!` par `silex-as` dès que la racine de la chaîne le porte (`toolchain-image.sh` l'y copie), et non plus par un `rustc` « nightly » avec LLVM. Le `rustc` de l'hôte est employé sans `RUSTC_BOOTSTRAP` : en « nightly », il nommait les symboles en v0.
- **`repro-smp`** (`scenario-noyau-entier.sh --smp 4`) : sous Silex à 4 cœurs, `sbuild -j 2` (réduit à une unité par la mémoire, et dit), le même noyau ; sur l'hôte, `-j 6` aussi.
- **Démarrage sur 4 cœurs** : le noyau de Cranelift ne démarre pas encore sur 4 cœurs (double faute dans la sonde de pile de `refill_groups`, cadre de 4 104 octets, sur le chemin du minuteur ; les piles des autres cœurs de Basalte ont 16 Kio) ; le noyau de LLVM, si. **La preuve de démarrage de cette version est faite sur un cœur** : les démarrages de `kernel-on-silex` se font sur un cœur. Basalte donne à ses piles des autres cœurs et de secours une marge et une page de garde ; une 0.19.x épinglera ce Basalte et démarrera sur 4 cœurs.
- **`llvm-vs-clif`** (`scripts/llvm-contre-clif.sh`) : texte 802 816 octets contre 344 064 (+133 %), données constantes +105 %, données +3 %, cadres de pile 421 096 octets contre 104 368 (+303 %), `objects::init` 8 808 contre 1 960 (+349 %), démarrage jusqu'à `init` 61 ms contre 60 (+2 %, KVM, médiane de cinq). **Décision mécanique (7.4)** : les versions livrées restent construites par LLVM.
- **`cadres`** (même outil) : la place que chaque fonction réserve sur la pile (descente nette de `rsp` au prologue, sondes de pile comprises) : la mesure de départ de R9.
- `silex-run.sh` : `PYRITE_GARDER=1` garde le dossier de travail (journal série) après une réussite.
- `essais.sh` : sous Silex, les essais de `stdtests` passent un à un (`--test-threads=1`). La porte de la 0.19.0 a vu `rwlock::poison_test_downgrade_observe` refusé à 4 cœurs (« no thread slot left (64 threads at most) ») : plusieurs essais de vingt fils chacun, lancés ensemble, épuisaient les 64 places de la std de Silex. Seul, chaque essai reste sous la borne ; ceux qui la dépassent restaient déjà sautés.
- Mesures (`kernel-on-silex`, KVM) : construction sous Silex 1585 s sur un cœur, 1793 s sur quatre ; recopie 456 à 475 s ; construction du même noyau sur l'hôte : quelques secondes (4 s mesurées à la main).
- Portes : porte ordinaire verte (troisième passe, après le correctif de `essais.sh`) ; porte de la chaîne verte en une passe (environ 9 h), `kernel-on-silex` avec et sans KVM sur un cœur, `check-codegen` et `repro` compris. La CI ne lance que la porte ordinaire, sans KVM (elle y passe `check-codegen` sur le noyau de la porte) ; les scénarios de la chaîne, `repro` et `llvm-contre-clif.sh` restent locaux.

## 0.18.0 — 2026-12-19 · « Silex construit son noyau »

- **`silex-as` en 16 et 32 bits** : `.code16`, `.code32`, `.code64` et `.org` ; mémoire sans base à la taille du mode, `moffs` hors du mode 64 bits, `rip` refusé hors du mode 64 bits, sauts lointains directs `ljmp`/`lcall sélecteur, décalage`. Le trampoline de démarrage des cœurs de Basalte (`smp.rs`) est assemblé à l'octet près comme GNU as, relocations comprises (corpus `demarrage.s`). Refus : `.org` en arrière, `.org` vers un symbole d'une autre section.
- **Exécutables dans `sbuild`** : cibles `bin` (`[[bin]]`, `src/main.rs`, `src/bin/*.rs`, `src/bin/*/main.rs`, `autobins`), dans le plan natif comme dans celui de cargo ; une unité par exécutable des paquets demandés, avec la bibliothèque du paquet ; `CARGO_BIN_NAME` ; exécutable copié sous son nom dans le dossier du profil, comme cargo.
- **`rustc-link-arg` et `rustc-link-arg-bins`** des scripts de construction, après les autres options, sur les unités qui se lient seulement.
- Essai `noyau_de_basalte` : `sbuild build -v -p basalte-kernel --release` lance les mêmes 25 commandes `rustc` que cargo (script `-T linker.ld` et `--orphan-handling=error` compris) ; le noyau a le même point d'entrée et les mêmes segments, aux mêmes adresses.
- **`wild` lie le noyau tel qu'il est** (correctif `toolchain/crates/libwild-0.10.0-silex.patch` étendu, écrit à la manière de l'amont, rien proposé en amont ; ni éditeur maison, ni changement de `linker.ld`) : avec PHDRS, un segment commence au compteur d'adresses, les en-têtes hors segment ne prennent pas de mémoire, les affectations de `.` passent avant le segment qu'elles précèdent (« Cannot move location counter backwards »), une section non chargée n'hérite pas des segments d'avant (« Missing memory offset »), pas de `.relro_padding` ; fin d'une section qui contient un `ALIGN` interne juste (`__rodata_start`) ; `*(.got)` place la table d'adresses globales où le script la met ; tables de l'éditeur (`.symtab`, `.strtab`, `.shstrtab`, relocations, groupes) jamais recopiées ; `--strip-debug` retire aussi les `.debug_*` placées par le script ; `/DISCARD/` de `.comment` retire l'identité de l'éditeur ; `R_X86_64_PLT32` vers un symbole non interposable relâchée même hors du texte.
- **Enveloppe `wild`** : une section vide n'est pas orpheline ; une orpheline est dite avec sa taille.
- Essais `toolchain/wild/tests/phdrs.rs` (objet à la manière du noyau, `tests/noyau/`) : mêmes segments que GNU ld 2.47. Le vrai noyau lié par `wild` sur l'hôte : même entrée et mêmes trois segments (R-X, R--, RW-) aux mêmes adresses que GNU ld ; il démarre sous QEMU avec la même sortie que celui de `xtask`.
- **Correctifs compilateur 0005 et 0006** : avec `panic = abort`, Cranelift ne nomme plus `rust_eh_personality` (tables de déroulement gardées) ; une fonction nommée par un opérande `sym` de `global_asm!` devient globale cachée, visible de l'objet que `silex-as` assemble à part (`smp::secondary`).
- **`silex-run.sh`** : `PYRITE_NOYAU=<elf>` démarre ce noyau à la place de celui de `xtask`.
- **Scénario `kernel-on-silex`** (`scripts/scenario-noyau-entier.sh`, avec et sans KVM) : sous Silex, `exemples/noyau-entier` fait construire par `sbuild` le noyau Basalte entier (`basalte-kernel`, 25 unités, script de construction compris, sans plan de l'hôte), `rustc` avec Cranelift, `global_asm!` par `silex-as`, lié par `wild` selon `linker.ld` ; le noyau est recopié au journal (base64, lignes numérotées), reconstitué sur l'hôte sans perte, entrée et segments vérifiés, puis démarré à la place de celui de `xtask` : il démarre, avec et sans KVM, lance `init` et `std-enfant quick` jusqu'au bout.
- **Pile de démarrage** : construit par Cranelift, le noyau débordait sa pile de démarrage de 64 Kio (`Kernel::new` : cadre de 32 Kio contre 8,6 avec LLVM ; `objects::init` 47 contre 18,9) ; Basalte 0.17.2 (d567399) construit `Kernel` en place et donne à sa pile une marge et une page de garde, épinglé ici. La réduction des cadres de Cranelift reste à la feuille de route.
- **Étapes qui vont sur le réseau** (`scripts/commun.sh`, `reseau`) : `git clone` et `git fetch` des dépôts frères (`basalte.sh`, `ardoise.sh`), `cargo fetch` (`basalte.sh`, `crates.sh`) et l'archive de sources (`chaine.sh`) attendent d'abord que `crates.io` se résolve (120 s au plus) et sont relancées une fois après un échec : le réseau de la machine de développement se coupe une minute pendant les essais Wi-Fi de Silex.
- **Préparation des scénarios dite en cas d'échec** (`preparer`) : les scénarios de la chaîne (`rustc-silex`, `kernel-crate-on-silex`, `sbuild-build`, `kernel-tests-on-silex`, `kernel-on-silex`) ne jettent plus la sortie de leurs étapes de préparation ; elle va dans `target/essai/<scénario>-preparation.txt`, dont les 200 dernières lignes sont écrites en cas d'échec.
- **Délais des scénarios de la chaîne** (gardes contre un blocage) portés à environ trois fois les durées mesurées sur une machine libre : la nuit du 18 au 19, machine chargée, tout allait deux fois moins vite qu'en 0.17.0 et `kernel-tests-on-silex` sans KVM a dépassé ses 2 h. `kernel-tests-on-silex` : 90 min avec KVM, 6 h sans ; `kernel-on-silex` : 2 h et 12 h ; `kernel-crate-on-silex` : 1 h et 4 h.
- **Porte de la chaîne en deux passes** : passe 1 de la construction de la chaîne jusqu'à `kernel-tests-on-silex` avec KVM ; passe 2, après le changement des seuls délais, de `kernel-tests-on-silex` sans KVM jusqu'à la fin (`kernel-on-silex` avec et sans KVM). Les étapes de la passe 1 ne dépendent pas de ces délais.
- **Ce que la CI prouve, et pas** : la CI joue `scripts/porte.sh` sans KVM, comme avant : essais de `wild` (`phdrs.rs`, segments comme GNU ld), de `silex-as` (16 et 32 bits contre GNU as) et de `sbuild` (`noyau_de_basalte` : mêmes commandes que cargo, même noyau) sur l'hôte. Elle ne construit pas la chaîne et ne lance pas `kernel-on-silex` (plus de trois heures sans KVM, au-delà d'un job de la CI) : la construction du noyau sous Silex et son démarrage ne sont prouvés que par `scripts/porte-chaine.sh`, en local, avec et sans KVM. La CI ne lance rien que la porte locale n'ait fait passer.
- Mesures : `kernel-on-silex` (machine de 5 Gio, `sbuild` à 3400 Mio, une unité à la fois) : construction de `basalte-kernel` (25 unités) en 1614 s avec KVM sur une machine libre, 2046 s pendant la porte, 10 581 s sans KVM ; recopie du noyau (1 417 660 octets, 19 690 lignes) en 481 à 511 s ; même noyau avec et sans KVM (entrée 0xffffffff80035c98, segments R-X 0xc4000, R-- 0x17858, RW- 0x23bd0). Cadres de pile, Cranelift contre LLVM : `Kernel::new` 32 Kio contre 8,6, `objects::init` 47 contre 18,9. Porte ordinaire en 17 min ; porte de la chaîne en deux passes (21 h 55 → 3 h 49, puis 3 h 55 → 9 h 51), nuit chargée.

## 0.17.1 — 2026-12-18 · « Basalte cherché avant l'essai »

- **CI rouge de la 0.17.0** (porte de qualité sans KVM) : l'essai `basalte` de `sbuild` (`tests/native.rs`) lance `cargo metadata --locked --offline` sur la copie de Basalte ; depuis Basalte 0.11.0, son `Cargo.lock` nomme `rustc-std-workspace-core` (crates.io, fonctionnalité `rustc-dep-of-std`), que cargo exige dans son cache dès qu'il lit ce verrou. Le cache de la CI ne l'avait pas, celui de la machine de développement si : la porte locale ne le voyait pas.
- Reproduit avec un `CARGO_HOME` vide (`scripts/basalte.sh` puis l'essai : « no matching package named `rustc-std-workspace-core` found »).
- **Correctif** : `scripts/basalte.sh`, qui prépare la copie pour la porte et pour les essais, y lance `cargo fetch --locked`. Prouvé avec un `CARGO_HOME` vide : l'essai `basalte` passe. Le YAML de la CI est inchangé (la porte appelle `scripts/basalte.sh` avant les essais de `sbuild`).

## 0.17.0 — 2026-12-18 · « sbuild fait son plan et lance les essais »

- **Plan natif** : `sbuild` lit lui-même `Cargo.toml` et `Cargo.lock` (héritage de l'espace de travail, dépendances `workspace = true`, renommages, optionnelles, plateformes `cfg(...)`, sources remplacées par `vendor/`) ; `sbuild plan --native` écrit le même plan que `cargo metadata`. `sbuild build` sans `--plan` ni `sbuild-plan.json` fait le sien. Sources d'un registre absentes (sous Silex, ni `vendor/` ni cache) : le plan se fait, seule une construction qui en a besoin est refusée.
- **Empreintes indépendantes de la racine** : un paquet de l'espace de travail est nommé par son chemin relatif ; les mêmes noms de fichiers sur l'hôte et sous Silex.
- **`sbuild test`** : construit les bibliothèques demandées avec leurs dépendances de développement (`--test`, fonctionnalités comprises, `panic` déroulé comme cargo) puis lance chaque exécutable d'essais depuis le dossier de son paquet ; ce qui suit `--` va aux essais. Commandes `rustc` identiques à `cargo test --no-run -v`.
- **Q8 tranchée** : le déroulement de Cranelift marche ; les essais `#[should_panic]` de `basalte-cap` passent construits par Cranelift.
- **Scénario `kernel-tests-on-silex`** (`scripts/scenario-essais-noyau.sh`, avec et sans KVM) : sous Silex, `sbuild test` sans plan de l'hôte construit pour Silex et lance les essais de `basalte-frame-alloc` et `basalte-cap`.
- **Volume de travail `pyrite-workd`** : second exécutable du paquet des services de la chaîne, un volume Ardoise en mémoire de 64 Mio qui accorde `work` en écriture ; le lanceur le monte sous `/work` (`PYRITE_WORK=1` dans `silex-run.sh`, service `work` de 112 Mio). Le volume d'`ardoised` (8 Mio, fixé par Ardoise) ne tient pas les essais construits en release (13 Mio).
- **`sbuild` se compte** : avant chaque lancement, il retire de son quota sa réserve (image, piles) et le double de son tas (allocateur global qui compte, `sbuild::memory`), ne lance que les unités qui tiennent encore et l'écrit (« Jobs reduced to N (sbuild uses … bytes of …) ») ; un lancement refusé faute de quota (`QuotaExceeded`) pendant que d'autres unités tournent remet l'unité à plus tard avec une unité de moins à la fois (« a launch was refused for lack of quota »). Avant, `-j 2` à 1100 Mio dans 2400 Mio échouait sur « no quota left for the child ». Essai : un quota qui porterait deux unités sans `sbuild` n'en lance qu'une, et la construction passe.
- **Un seul `silex-as` à la fois** (correctif compilateur 0004) : Cranelift compile les unités de code en parallèle et chacune lançait son assembleur au quota de l'éditeur de liens (`SILEX_CHILD_QUOTA`, le quart de celui de `rustc`), payé sur le quota de `rustc` : à plusieurs à la fois, « no quota left for the child ». `silex-as` est désormais lancé un à la fois, à quota fixe de 64 Mio.
- Essais : `graphes_aleatoires` (20 espaces de travail tirés au hasard, même plan que `cargo metadata`), `construction_sans_plan`, `registre_absent`, `essais_comme_cargo`.
- Mesures (`kernel-tests-on-silex`) : plan fait par `sbuild` en 16 s ; `sbuild test` (quinze unités et les deux exécutables d'essais lancés) en 833 s avec KVM, que `sbuild` ait 3400 Mio (deux unités à la fois) ou 2400 Mio (une seule, il le dit), 4816 s sans KVM ; délai du scénario 1800 s avec KVM, 7200 s sans. Porte ordinaire verte ; porte de la chaîne verte en 12 317 s.

## 0.16.0 — 2026-12-18 · « Des scripts de construction dans leur bac à sable »

- **Scripts de construction** : `sbuild` compile le `build.rs` d'un
  paquet pour l'hôte, le lance, et règle la bibliothèque par ce qu'il
  écrit (`cargo::` et `cargo:` : `rustc-cfg`, `rustc-check-cfg`,
  `rustc-env`, `rustc-link-search`, `rustc-link-lib`, `metadata`,
  `warning`, `rerun-if-changed`, `rerun-if-env-changed` ; le reste
  refusé), dans l'ordre de cargo. Environnement de cargo pour le script
  (`OUT_DIR`, `TARGET`, `HOST`, `PROFILE`, `CARGO_FEATURE_*`,
  `CARGO_CFG_*`, `DEP_<links>_*`…) et pour `rustc` (`CARGO_PKG_*`…).
  Relance selon le contenu de ce que la dernière sortie nomme.
- **L'hôte à part** : fonctionnalités résolues séparément pour la cible et
  pour ce qui construit (scripts et leurs dépendances), profil
  `build-override` par défaut de cargo, sans les `rustflags` de la cible.
- **Bac à sable sous Silex** : le script ne reçoit rien de `sbuild`, sauf
  l'espace de travail en lecture seule et son `OUT_DIR` en écriture, par
  deux poignées dérivées bornées à leur dossier (droit `SEND` seul), sous
  son quota. Correctif 0022 de `std` : `std::os::silex::fs::derive` et
  `Derived` (rendue au service à sa fin, qui la révoque avec ses copies) ;
  `silex-rt-std` : `KernelLink::call_taking`, `Files::derive`,
  `Files::release`, essayés contre le vrai service d'Ardoise.
- **`-j` selon la mémoire** : unités en parallèle dès que leurs
  dépendances sont faites ; `--memory`, `--job-memory`, `--reserve`
  ramènent `-j` à ce qui tient, `quota.memory` refuse avant tout
  lancement si rien ne tient ; sous Silex, chaque enfant reçoit ce quota
  (`--link-memory` pour les enfants de `rustc`).
- **Verrou** : un seul `sbuild` par dossier de construction
  (`.sbuild-lock` créé exclusivement).
- **`vendor/`** : paquets copiés par `cargo vendor` construits comme par
  cargo (`--cap-lints allow`, chemin entier).
- **Éditeur de liens** : `CARGO_TARGET_<TRIPLE>_LINKER` et
  `target.<triple>.linker`, pour la cible et pour l'hôte.
- **`-v`** : écrit chaque commande lancée (`Running`) comme `cargo build
  -v` ; `sbuild-vs-cargo` compare ainsi de vraies constructions avec
  scripts (`tests/scripts`, `dev` et `release` : mêmes sept commandes
  `rustc`, même `OUT_DIR`), les unités repérées par dossier de sortie.
- **Scénario `sbuild-build`** (`exemples/scripts`,
  `scripts/scenario-scripts.sh`, porte de la chaîne) : sous Silex, refus
  `quota.memory` sans rien lancer, `-j 4` ramené à 3, sept unités et deux
  scripts compilés pour Silex, liés par `wild`, lancés dans leur bac à
  sable (vu de l'intérieur), quatre `.rlib` de la cible identiques à
  l'octet à celles de l'hôte, seconde passe vide.
- **`rustc-hote`** : sa racine a aussi la `std` de l'hôte de l'étape 1 et
  `rust-lld`, pour lier les scripts sur l'hôte.
- **Quota de `rustc -vV`** : sous Silex, `sbuild` lance aussi ses
  questions à `rustc` sous le quota d'une unité (un enfant sans quota n'a
  que 16 Mio et le chargeur refuse `rustc`).
- **`std`** : un refus du chargeur dit sa raison (« the loader refused the
  program (segment) »), correctif 0011.
- Mesures : sept unités en 263 à 267 s sous Silex avec KVM (seconde
  passe en 16 s), 1328 s sans KVM (seconde passe en 79 s) ; porte de la
  chaîne verte en 7563 s.

## 0.15.0 — 2026-12-17 · « Un crate du noyau construit sous Silex »

Jalon 5.4, deuxième version : `sbuild` tourne sous Silex et y construit deux bibliothèques du noyau Basalte, octet pour octet comme sur l'hôte.

- **`core` et `alloc` de `x86_64-unknown-none`** construits par la chaîne (`x.py build --stage 1 library`, cible ajoutée) et rangés sous `/toolchain/lib/rustlib/x86_64-unknown-none/lib` d'après le relevé de `x.py`.
- **`sbuild` sous Silex** : `/toolchain/bin/sbuild`, lancé par `exemples/noyau` dans une copie de l'espace de travail de Basalte (`/toolchain/essais/basalte`, plan fait sur l'hôte), construit `basalte-frame-alloc` et `basalte-cap` avec leurs dépendances (douze bibliothèques) par `/toolchain/bin/rustc`, chacun sous son quota ; la seconde passe ne refait rien. `RUSTFLAGS` et `CARGO_ENCODED_RUSTFLAGS` remplacent les `rustflags` de `.cargo/config.toml`, comme pour cargo (essai `rustflags_de_l_environnement`).
- **Scénario `kernel-crate-on-silex`** (`scripts/scenario-noyau.sh`, dans la porte de la chaîne, avec et sans KVM) : chaque `.rlib` faite sous Silex est identique à l'octet à celle du `rustc` de l'hôte ; une différence est écrite en lignes courtes (position, 32 octets de chaque côté).
- **`rustc` de l'hôte avec Cranelift** (`toolchain/rustc-hote/main.rs`, construit par `scripts/chaine.sh --rustc` dans `target/chaine/rustc-hote`) : le `rustc` de l'étape 1, lié statiquement, ne charge pas le moteur Cranelift en bibliothèque dynamique (« cannot allocate memory in static TLS block ») ; ce programme lie la `rlib` du moteur au pilote, comme le `rustc` de Silex.
- **Trois écarts trouvés et supprimés** entre l'hôte et Silex : `trimmed_def_paths`, que `rustc_driver::main` pose et qui entre dans le hachage de la crate (même une crate vide `no_core` différait) ; la révision git de Pyrite dans le numéro de Cranelift (`.comment` des objets), prise pour l'hôte seulement (`GIT_CEILING_DIRECTORIES` posé pour toute la construction de la chaîne, construction marquée refaite) ; les sources de l'hôte rendues aux chemins de `core` dans les messages de panique, la racine de l'hôte ayant `lib/rustlib/src` (racine du `rustc` de l'hôte réduite aux bibliothèques de `x86_64-unknown-none`, comme `/toolchain`).
- Mesures : avec KVM, douze bibliothèques en 479 à 493 s sous Silex, seconde passe en 16 s ; sans KVM, 2393 s (40 min) machine calme, 3494 s (58 min) machine chargée, seconde passe en 79 s. Délai du scénario : 1800 s avec KVM, 5400 s sans (3600 s ne suffisaient pas à la seconde passe sans KVM).
- Pas encore : essais de logique de `frame-alloc` et `cap` sous Silex (`scripts/essais.sh` les construit avec `-Zbuild-std` et `basalte-arch` y voit deux `core`) ; images projetées de Basalte v0.17.0 pour lancer `rustc` sans copie (version suivante).
- Conception (11.8), plan 5.4, NOTICE et README à jour.

## 0.14.2 — 2026-12-17 · « Sans couleur »

- La CI de 0.14.1 échouait à `sbuild-vs-cargo` (`tests/vs_cargo.rs`) : côté cargo, aucune commande lue. La CI pose `CARGO_TERM_COLOR=always` ; `cargo build -v` glissait alors des séquences d'échappement devant `Running`, que l'essai ne reconnaissait plus, et la comparaison portait sur une liste vide. Reproduit avec `CARGO_TERM_COLOR=always` (même ligne en échec), puis avec un `CARGO_HOME` et un dossier de construction vides.
- L'essai lance cargo avec `--color never` et sans les variables `CARGO_TERM_*` ; dans un dossier de construction neuf, il exige au moins une commande `rustc` lue, sinon il échoue en citant la sortie de cargo, au lieu de comparer à vide.
- Vert avec et sans `CARGO_TERM_COLOR=always`, avec un `CARGO_HOME` vide ; porte ordinaire verte sous `CARGO_TERM_COLOR=always`.

## 0.14.1 — 2026-12-17 · « Les empreintes par Onyx »

- `sbuild` calcule ses empreintes (nommage et contenu) par `onyx_crypto::digest::Sha256Stream` (Onyx v0.13.0, fonctionnalité `hash`, dépendance git épinglée sur le tag) au lieu de la crate `sha2` : Onyx est la seule couche cryptographique de Silex. Mêmes empreintes qu'en 0.14.0 : un essai fixe la valeur de référence de l'empreinte de nommage, `sbuild-vs-cargo` et la construction réelle repassent.
- `sbuild` pour Silex reconstruit (957 Ko, conforme).
- NOTICE et conception (11.7) à jour.

## 0.14.0 — 2026-12-17 · « sbuild sur l'hôte »

Jalon 5.4, première version : le pilote de construction qui remplacera `cargo` sous Silex lance `rustc` comme `cargo build -v`.

- **`sbuild`** (`toolchain/sbuild`) : `sbuild plan --target <cible>` écrit le plan (`cargo metadata --all-features --filter-platform`, sur l'hôte) ; `sbuild build` le lit avec les `Cargo.toml` (lints, profils) et `.cargo/config.toml` (`rustflags`), et construit les bibliothèques de l'espace de travail, dépendances d'abord. Options : `--target`, `-p`, `--release`, `--features`, `--no-default-features`, `--plan`, `--target-dir`, `--rustc`, `--dry-run`.
- **Fonctionnalités résolues par `sbuild`** (résolveur 2 : `dep:`, `x/f`, `x?/f`, implicites) : celles de `cargo metadata` unifient les dépendances de développement (`basalte-slab` y a `sim`, que `cargo build` ne passe pas) ; écart au plan 5.4, écrit.
- **Reconstruire selon le contenu** : empreinte de la version de `rustc`, des arguments, du contenu des sources du fichier `.d` et des dépendances ; une date changée seule ne refait rien.
- **`sbuild-vs-cargo`** (essais sur l'hôte, dans la porte) : les 24 bibliothèques `no_std` de Basalte, `dev` et `release`, et un espace d'essai (défauts, optionnelles, faibles, renommage, nom de bibliothèque à part, lints, profils, `rustflags`) : mêmes commandes `rustc` que `cargo build -v`, aux empreintes de nommage près ; construction réelle, seconde passe sans rien à faire, chaîne des dépendants refaite après un changement, unité en échec laissée à refaire. Refusés par un message : `build.rs`, macros procédurales, `vendor/`, `lto`.
- `sbuild` construit pour Silex (960 Ko, conforme), pas encore lancé sous Silex (0.15.0).
- Plan 5.4 comparé à l'état réel et découpé (0.15.0 : premier crate du noyau sous Silex ; 0.16.0 : `build.rs`, `-j`, verrou) ; le trampoline 16 bits de `silex-as` n'est pas requis (seul `kernel/src/smp.rs` l'emploie, jalon 5.6).
- NOTICE, conception (étape 5 : 11.7), plan 5.4, README à jour.

## 0.13.0 — 2026-12-17 · « Macros isolées, assembleur sous Silex »

Jalon 5.3 fini, hors l'éditeur `edit` (qui attend le terminal) : la macro procédurale tourne sans rien de `rustc`, avec une échéance, et `asm!` et `global_asm!` s'assemblent sous Silex.

- **La macro sans rien de `rustc`** : `std::os::silex::process::CommandExt::sandbox` (correctif de `library/` 0021) lance un enfant sans le journal, le service de fichiers ni l'espace de noms de son parent ; `rustc` lance ainsi chaque macro (`--list` et `--expand`). Tout chemin y rend `Unsupported`, même la source que `rustc` compile.
- **Échéance** : `SILEX_PROC_MACRO_DEADLINE` secondes (600 par défaut) ; un fil de garde tue la macro au-delà, et `rustc` rapporte `did not finish within N s: killed` comme une panique de la macro, puis finit avec 1. Une macro qui parle hors protocole est aussi tuée.
- **Canal du protocole** : `std::os::silex::io::take_stdio` (correctifs 0021 et `silex-rt-std`) donne au pont l'entrée et la sortie standard de la macro, à lui seul ; `println!` dans une macro va sur sa sortie d'erreur et son entrée est vide : le pont ne casse plus.
- **Protocole éprouvé** : sept essais de `proc_macro::bridge::remote`, lancés sous Silex par `x.py test library/proc_macro` (`chaine.sh --essais`) : trames tronquées, trop longues (refusées avant lecture), inattendues, liste tronquée à chaque octet ou fausse ; chaque cas rend une erreur, jamais une panique de `rustc`.
- **`silex-as`** (`toolchain/silex-as`), assembleur écrit en Rust : syntaxe Intel de GNU as (celle de cg_clif), encodage par `iced-x86` (MIT), objet ELF par `object`, aucun C ; directives de section, symbole, données, alignement, `.set`, macros, `.irp`, `.rept`, `.if` ; relaxation des sauts et bourrage identiques à GNU as ; le reste (AT&T, `.code16`, `.cfi_*`, groupes, `@GOTPCREL`) refusé avec le numéro de ligne. Sur l'hôte, le corpus tiré de Basalte (entrée, `usercopy`, noyau hors `smp.rs`, bibliothèque de l'espace utilisateur) et des cas écrits à la main sont identiques à GNU as 2.47 (sections, symboles, relocations), sortie déterministe. Exécutable pour Silex de 1,5 Mo, mis au volume de la chaîne (`/toolchain/bin/silex-as`). Choix écrit dans la conception de l'étape 5 (11.6).
- **Correctif du compilateur 0004** : sous Silex, cg_clif lance `<racine>/bin/silex-as` au lieu de relancer `rustc` avec LLVM, et prend les opérandes `sym` (`inline_asm_sym`).
- **Scénario `rustc-silex`** : la dérivation maison et la crate qui la dérive, plus une macro qui lit des fichiers (`Unsupported` partout), une qui écrit 300 lignes sur sa sortie standard et lit son entrée (`0 octets lus`), une qui panique et une qui boucle (tuée à 30 s, les deux rapportées, `rustc` finit avec 1) ; puis une crate avec `asm!` (`inout`, étiquettes numérotées, `lock xadd`, `bswap`) et `global_asm!` (sections, `.p2align`, données, opérandes `const` et `sym`) compilée sous Silex et lancée : `asm: 16 10 14 21 42 0x78563412`. Avec et sans KVM : 36 à 40 s par `rustc` avec KVM, 174 à 194 s sans ; la crate dont les macros paniquent et bouclent, 64 s et 196 s.
- Portes : format, clippy et essais de `silex-as` sur l'hôte (contre GNU as), construction pour la cible (voie légère et chaîne), conformité de l'exécutable ; délai du scénario `rustc-silex` porté à 45 min sans KVM.
- NOTICE, conception (étape 5 : 11.5, 11.6), plan 5.3, README à jour.

## 0.12.0 — 2026-12-17 · « Macros procédurales sous Silex »

Jalon 5.3, première version : une crate qui dérive une macro procédurale maison se compile et s'exécute sous Silex.

- **Une macro, un processus** : Silex ne charge pas de bibliothèque dynamique ; sur un `rustc` qui tourne sur Silex, une crate `proc-macro` est liée en exécutable (`static-pie`, par `wild`), dont le harnais des macros fournit le point d'entrée (`proc_macro::bridge::remote::serve`). `rustc` le lance avec `--list` (genre, nom et attributs d'aide de chaque macro) au lieu de `dlopen`, puis avec `--expand <n>` pour chaque déroulement : le pont de `proc_macro`, déjà fait de tampons d'octets, passe par l'entrée et la sortie standard de l'enfant (trames étiquette + longueur, 1 Gio au plus). Une macro qui meurt, se tait ou parle hors protocole devient une panique de la macro, rapportée par `rustc` ; sa sortie d'erreur est recopiée sur celle de `rustc` et citée quand elle échoue. Choix écrit dans la conception de l'étape 5 (11.5).
- **Correctifs** : du compilateur, `0003-macros-procedurales-silex` (sortie `proc-macro` permise et liée en exécutable, point d'entrée, chargement par `--list`, section `.rustc` des métadonnées marquée `SHF_GNU_RETAIN` — `wild` la jetait —, Cranelift construit avec son dérouleur : sans lui, `catch_unwind` ne rattrapait rien dans le code compilé sous Silex) ; de `library/`, `0020-silex-macros-procedurales` (`proc_macro::bridge::remote`). La chaîne de l'hôte ne change pas : un premier essai, qui valait aussi pour elle, faisait des macros du compilateur des exécutables de Silex et le compilateur pour Silex ne se liait plus.
- **Scénario `rustc-silex`** : sous Silex, `#[proc_macro_derive(Bonjour, attributes(salut))]` (édition 2021) compilée en `/libbonjour_derive.so`, une crate (édition 2024) qui la dérive compilée et lancée (`bonjour de Silex, champ salut`), une macro qui panique rapportée par `rustc` (`proc macro panicked`, code 1) ; avec et sans KVM (36 à 38 s par `rustc` avec KVM, 218 à 234 s sans). Rouges vus d'abord : `dropping unsupported crate type proc-macro`, puis `no .rustc section`, puis la macro qui panique finissant avec 101.
- Exécuteur : délai de 30 min pour la compilation sans KVM.
- Conception (étape 5 : 11.5), plan 5.3, README à jour.

## 0.11.2 — 2026-12-17 · « Ce que coûte la lecture »

- **A1 mesurée** : `exemples/compilation` relit, après la compilation, ce que `rustc` et `wild` lisent (`measure: reading rustc…`, `measure: reading toolchain…`). Lire l'exécutable `rustc` (82,7 Mo) prend 16,9 s avec KVM et 84,8 s sans, 43 % de `rustc bonjour.rs` (39,6 s et 198,0 s) ; lire `rustc`, `wild` et la `std` de la cible (205 Mo) prend 40,8 s et 202,7 s, autant que toute la compilation (4,9 Mo/s avec KVM, 1,0 Mo/s sans). Ce qu'images partagées en lecture seule feraient gagner est écrit dans les exigences amont (« A1 mesurée »). Le scénario `rustc-silex` exige la mesure.
- **Jalon 5.2 fermé** : bilan preuve par preuve dans son plan ; `hello-repro` reporté au jalon 5.7, `rustc-ui-smoke` au jalon 5.6, `rustc-quota` au shell ; cible de temps (< 1 s) non tenue faute d'A1.
- README à jour.

## 0.11.1 — 2026-12-17 · « La cible du service en CI »

- La CI de 0.11.0 échouait à l'étape du service de la chaîne : `error[E0463]: can't find crate for core`, la cible `x86_64-unknown-none` de `pyrite-toolchaind` n'étant pas installée (elle l'était sur la machine de développement). `rust-toolchain.toml` la liste désormais (`targets`), et `rustup toolchain install` de la CI la pose. Échec reproduit avec un `RUSTUP_HOME` neuf, puis porte complète verte dans ce même environnement neuf (chaîne épinglée et nightly de Miri installées comme en CI).

## 0.11.0 — 2026-12-17 · « Bonjour, compilé sous Silex »

Le premier programme compilé, lié et lancé sous Silex : `rustc bonjour.rs` produit un exécutable sur le volume d'Ardoise, qui écrit `bonjour`.

- **Éditeur de liens `wild` sur Silex** (`toolchain/wild`) : la crate `libwild` 0.10.0 (crates.io, MIT OR Apache-2.0) avec un système de fichiers fait de `std::fs` (entrées lues en entier, Silex ne projetant pas de fichier ; sortie remplie en mémoire, écrite à la fin), trois essais sur l'hôte. Construit pour la cible par la voie légère et mis au volume de la chaîne : `/toolchain/bin/wild`. Choix écrit dans la conception de l'étape 5 (11.4).
- **`libwild` corrigé** (`toolchain/crates/libwild-0.10.0-silex.patch`, `essais/crates-corrigees.txt`) : `-z separate-loadable-segments`, que la cible passe, est pris en charge (chaque segment chargé commence à une page, dans le fichier comme en mémoire) ; sans lui, le chargeur de Basalte refusait l'exécutable (« segment address not page aligned »). `getrandom` 0.4 prend la copie corrigée des essais.
- **Quota de l'éditeur de liens** : sans `CommandExt::quota`, la `std` prend la variable d'environnement `SILEX_CHILD_QUOTA` (octets) du parent, sinon 16 Mio (correctif de `library/` 0019) ; `rustc`, qui lance l'éditeur de liens sans quota, le dote ainsi. Rouge vu d'abord : `wild` lancé par `rustc` manquait de mémoire (`out of memory` à la lecture de `libcompiler_builtins`). `rustc` pour Silex reconstruit avec.
- **Scénario `rustc-silex`** : `exemples/compilation` lance `rustc --edition 2024 -C linker=/toolchain/bin/wild -o /bonjour /bonjour.rs` (640 Mio, `wild` 128 Mio), vérifie l'exécutable (ELF indépendant de la position, x86-64), le lance par `std::process::Command::new("/bonjour")` et lit `bonjour` : 38 à 39 s avec KVM, 194 s sans. Sur l'hôte, un `bonjour` pour Silex lié par le même `wild` démarre sous QEMU.
- Porte : format, clippy et essais de `toolchain/wild` sur l'hôte, construction pour la cible.
- NOTICE (licences de `libwild` et de ses dépendances), conception (étape 4 : 9.2 ; étape 5 : 11.4), plan 5.1, README à jour.

## 0.10.0 — 2026-12-17 · « Compiler sous Silex »

`rustc` compile un programme sous Silex : `bonjour.rs`, écrit sur le volume d'Ardoise, devient un objet.

- **Espace de noms** (Basalte 0.13.0, bloc de lancement de version 2) : `silex_rt_std::namespace` choisit le service de fichiers d'un chemin au préfixe le plus long, composant par composant, après résolution de `.` et `..` (huit essais, sur l'hôte et sous Miri) ; `std::fs` y passe (un fichier ouvert garde son service ; renommer d'un service à l'autre : `CrossesDevices`) ; un enfant reçoit les entrées que son parent peut transmettre, et celles de `std::os::silex::process::CommandExt::mount(préfixe, poignée, droits)` (Basalte `spawn_in`) ; `std::os::silex::env::endpoints()` rend les capacités `endpoint:` d'un service. Correctif de `library/` 0018.
- **`/toolchain`** : `scripts/toolchain-image.sh` fabrique un volume Ardoise (189 Mio) avec `toolchain/bin/rustc` et la `std` de la cible (seulement les fichiers du relevé de `x.py`) ; `pyrite-toolchaind` (`services/`, service `no_std` au-dessus d'`ardoise-serve`) le sert en lecture seule, lu en place dans l'image de démarrage, monté en lecture seule par `ardoise-core` ; le lanceur le monte sous `/toolchain` (`PYRITE_TOOLCHAIN=1 scripts/silex-run.sh`). Le volume voyage dans une section `.pyrite_volume` du service : l'image de démarrage n'accepte que des exécutables (demande amont A25).
- **Compiler** : `exemples/compilation` trouve `libstd` sous `/toolchain`, se voit refuser d'y écrire, écrit `/bonjour.rs`, lance `/toolchain/bin/rustc --emit obj` par `std::process::Command` et vérifie `/bonjour.o` (ELF relocatable x86-64 qui définit `main`) : 33 à 37 s avec KVM, 169 à 185 s sans (machine de 1,5 Gio, `rustc` à 640 Mio ; lire `rustc` et les `rmeta` par messages de 256 octets en prend l'essentiel). Scénario `rustc-silex` étendu, avec et sans KVM ; rouge vu d'abord (le `rustc` de 0.9.0 : `E0463`, `std` introuvable).
- Porte : format et clippy de `pyrite-toolchaind` ; `std-compilation` vérifié par `scripts/conformes.sh`.
- Conception (étape 4 : 9.2 ; étape 5 : 11.3), plan 5.1, exigences amont (A25), README à jour (l'état disait encore 0.8.0).

## 0.9.0 — 2026-12-17 · « Écrire des fichiers »

Premier pas vers un « bonjour » compilé sous Silex : `rustc` devra y écrire ses objets et son exécutable.

- **`std::fs` en écriture** sur le service de fichiers d'Ardoise : `File::create`, `create_new`, `OpenOptions` (`write`, `append`, `create`, `create_new`, `truncate`), `write` (par messages de 256 octets), `set_len`, `sync_all` et `sync_data` (validation du volume), `create_dir`, `create_dir_all`, `remove_file`, `remove_dir`, `remove_dir_all`, `rename` (remplace une cible de même genre : A5, fourni par Ardoise), `copy`, `fs::write`. Ce que le service accorde décide : un sous-arbre en lecture seule refuse toute écriture. Droits et dates posées restent `Unsupported` (Ardoise n'en a pas). Correctif de `library/` 0017 ; `silex_rt_std::fs` gagne `Access`, `open`, `write`, `set_len`, `make_dir`, `rename`, `remove_file`, `remove_dir`, `sync`.
- **Essais contre le vrai service** : sur l'hôte et sous Miri, `silex_rt_std::fs` parle à `ardoise-serve` sur un volume Ardoise en mémoire (dépendances d'essai) : créer et relire sur plusieurs messages, vider, fixer la taille, `create_new`, dossiers, renommer, supprimer, valider, rien hors du sous-arbre, sous-arbre en lecture seule refusé.
- **Scénario `std-fs`** : le programme écrit 1 000 octets, ajoute, relit, renomme, copie, supprime, crée et supprime une arborescence, valide le volume, avec et sans KVM. Rouge vu d'abord avec la `std` en lecture seule (`escape create: Unsupported instead of NotFound`).
- **Ardoise 0.16.1** (`1594064`) épinglé : `ardoised` reçoit `receive+tag` dans les manifestes des scénarios et de l'exécuteur.
- **Exécuteur** : le lanceur crée `/tmp` sur le volume avant de lancer l'essai ; l'essai `create_dir_all_bare` de `std/tests` n'est plus sauté (459 essais d'intégration de `std` passent, 11 sautés).
- Exigences amont (A5 fourni), conception (9.2, 9.5), plan 4.2, README à jour.

## 0.8.0 — 2026-12-17 · « rustc sur Silex »

Jalon 5.1, deuxième version : un `rustc` construit pour Silex tourne sous QEMU.

- **`scripts/chaine.sh --rustc`** : avec le `rustc` de l'étape 1 de la chaîne, `x.py build --stage 2 rustc_codegen_cranelift --host x86_64-unknown-silex` construit les crates du compilateur et le moteur Cranelift pour Silex, en `rlib` (Silex n'a pas de bibliothèque dynamique : le relais `rustc` de `bootstrap` retire `dylib`), sans construire LLVM pour Silex (`codegen-backends = ["cranelift"]` pour la cible dans `toolchain/bootstrap.toml`). Une édition de liens de plus donne **un seul exécutable statique** de 79 Mio, `target/chaine/rustc-silex/bin/rustc` : le programme d'entrée `toolchain/rustc-silex/main.rs` inscrit Cranelift auprès de `rustc_interface` (`STATIC_CODEGEN_BACKEND`) puis appelle `rustc_driver::main`. Aucun symbole de LLVM, aucun chemin de la machine de construction.
- **Correctif du compilateur `0002-rustc-sur-silex`** (seize fichiers) : `rustc_driver` et Cranelift aussi en `rlib` ; `memmap2` remplacé par la lecture en mémoire ; ni `ctrlc` ni signaux ; pas de chargement dynamique (une macro procédurale ou un moteur en bibliothèque est refusé avec un message) ; `current_dll_path` absent, racine de la chaîne par défaut `/toolchain` ; crates vendues `stacker` (pile allouée, comme Hermit), `getrandom` (`RDRAND`), `target-lexicon` (Silex vu comme `x86_64-unknown-none`). `0001` complété pour `bootstrap` (valeur `silex` de `target_os` connue des contrôles de configuration, moteur en `rlib` accepté, ni `rust-lld` ni LLVM construits pour un compilateur qui tourne sur Silex : sans cela, `x.py` construisait LLVM pour Silex et échouait). `chaine.sh` vide les sommes de fichiers des crates vendues corrigées et refait les constructions du compilateur pour Silex quand l'une d'elles change (Cargo ne regarde pas leur date). `toolchain/bootstrap.toml` écrit le réglage d'édition de liens du compilateur de l'hôte (`default-linker-linux-override`), que `x.py` n'appliquait qu'avec l'hôte Linux parmi les hôtes construits : sans lui, chaque passage de `--rustc` à une construction ordinaire refaisait tout le compilateur de l'étape 1 (vu par le journal des empreintes de Cargo : `CFG_DEFAULT_LINKER_SELF_CONTAINED_LLD_CC`). Le numéro de version de Cranelift ne prend plus la révision du dépôt de Pyrite (`GIT_CEILING_DIRECTORIES`) : rouge vu, `0.130.0-8c33ec012`.
- **Scénario `rustc-silex`** (`scripts/scenario-rustc.sh`, avec et sans KVM, machine de 768 Mio) : `rustc -vV` (hôte `x86_64-unknown-silex`, `Cranelift version: 0.130.0`, aucune version de LLVM), `rustc --print cfg` (configuration de la cible calculée par Cranelift, `target_os="silex"`), et `rustc --crate-type lib /Bienvenue.txt` : le fichier est lu par `std::fs` au service d'Ardoise, analysé, et refusé avec le diagnostic attendu (`` expected one of `!` or `::`, found `dans` ``, ligne 1, colonne 11). Rouge vu d'abord : `Failed finding sysroot` (pas de bibliothèque à situer), puis `failed to find a codegen-backends folder` (moteur non lié).
- **Exécuteur** (`scripts/silex-run.sh`) : `PYRITE_MEMOIRE` (nouvelle option `--memoire` de `pyrite-banc`, essais d'abord), `PYRITE_RESERVE`, `PYRITE_QUOTA` et `PYRITE_QUOTA_ENFANT` (quota de `test`, que le lanceur lit en tête de ses arguments) ; sans elles, rien ne change.
- **Porte de la chaîne** : `rustc` pour Silex construit, statique, sans LLVM ni chemin de la machine, scénario `rustc-silex` avec et sans KVM.
- **Pas encore** : compiler un programme sur Silex (`std` de la cible sous `/toolchain`, écriture de fichiers, éditeur de liens `wild`) ; `clif-kernel`, `wild`, `silex-pe`, rapport d'étude.
- Conception (étape 4 : 9.5 ; étape 5 : 11, 11.2, 14), plan 5.1, README à jour.

## 0.7.1 — 2026-12-16 · « L'heure sans appel au noyau »

Basalte 0.15.0 (`5b49db7`) épinglé : il fournit A24 (0.15.0) et A23 (0.14.0).

- **`Instant::now()` sans appel au noyau** : `silex_rt_std::sys::monotonic_ns` lit `basalte_sys::clock_monotonic` (compteur de cycles et page de l'horloge projetée en lecture seule, repli sur `clock_now`) au lieu de `clock_now`. La garantie de non-recul reste : la plus grande valeur rendue est gardée, lue d'abord et écrite seulement quand l'horloge avance (pas de ligne de cache disputée à chaque lecture).
- **`instant_monotonic_concurrent` rétabli** (exclusion retirée de `essais/exclusions.txt`) : 40 millions de lectures sur 8 fils en **2,3 s sans KVM** sur un cœur de l'hôte, avec l'exécuteur de la mesure de 0.6.2 (314 s avant), 1,2 s avec KVM (7 s avant) ; `stdtests` passe en entier sans KVM (458 essais).
- **Journal de l'exécuteur à 8 Kio/s** : le manifeste de `scripts/silex-run.sh` accorde `log:rate=8K+give` au lanceur ; la cadence de 1 900 octets par seconde est retirée, remplacée par celle du débit accordé (7 800 octets par seconde, rafale de 16 Kio). Sans aucune cadence, le noyau refusait des lignes (220 perdues dans les essais de `core`, rouge vu) : le débit de 8 Kio/s ne suffit pas à une rafale de libtest.
- Exigences amont (A23, A24 fournies), conception (9.2, 9.5), plan 4.5, README à jour.

## 0.7.0 — 2026-12-16 · « La chaîne de Pyrite »

Jalon 5.1, première version : la vraie chaîne reconstruite par `x.py` sur l'hôte pour `x86_64-unknown-silex`.

- **`scripts/chaine.sh`** : archive de sources officielle `rustc-1.96.0-src.tar.xz` (somme SHA-256 vérifiée, LLVM et crates vendues compris), correctifs du compilateur (`toolchain/compilateur/`) et de `library/` (`toolchain/patches/`, les mêmes que la voie légère), `toolchain/bootstrap.toml` ; `x.py build --stage 1` de `library` pour l'hôte et pour Silex, puis de `cargo` ; chaîne liée à rustup sous le nom **`pyrite`** (`rustc 1.96.0 (…) (Pyrite)`, LLVM 22.1.2 construit depuis ses sources, `rust-lld`, `cargo`). Un changement de correctif ne refait que ce qu'il touche (sources recopiées par `rsync --checksum`) : 79 s pour un correctif de `library/`.
- **Cible intégrée au compilateur** (`x86_64_unknown_silex.rs`, `Os::Silex`) : même spécification que `toolchain/x86_64-unknown-silex.attendu.json`, vérifié par `PYRITE_CHAINE=1 scripts/cible.sh` ; `bootstrap` la connaît (pas de compilateur C, `compiler-builtins-mem`, `rust-lld` direct), `rustdoc` aussi.
- **Sans `RUSTC_BOOTSTRAP`** : `cargo +pyrite build --target x86_64-unknown-silex` construit un programme pour Silex sans `-Zbuild-std` ni fonctionnalité instable. `std::os::silex` devient stable dans la `std` de Pyrite (correctif 0016, `since = "1.96.0"`) ; les exemples n'ont plus `#![feature(silex_ext)]`.
- **Avec la chaîne** (`PYRITE_CHAINE=1` pour `std.sh`, `scenario.sh`, `essais.sh`, `essais-tous.sh`, `cible.sh`) : les exemples construits sont conformes (`scripts/conformes.sh`, tiré de la porte), les huit scénarios passent avec et sans KVM, `std-fils` sur 4 cœurs, et les essais Rust sous Silex donnent les mêmes issues que sur l'hôte (`coretests`, `alloctests`, essais d'intégration de `std`, `memchr`, `hashbrown`, `regex`, `regex-syntax`, `serde_json`, `smallvec`, `either`, `fnv`, `essais-std`).
- **Essais unitaires de `std` sous Silex**, reportés depuis 0.6.1 : `scripts/chaine.sh --essais` lance `x.py test library/std --target x86_64-unknown-silex` avec `scripts/silex-run.sh` pour exécuteur : 315 essais unitaires et les essais de `std/tests`, 796 réussis, aucun échec, 2 ignorés par les essais eux-mêmes. Rouge vu d'abord : 46 erreurs de compilation (modules d'essais `fs`, `process`, `os::raw`, puis `net::tcp`), retirés pour Silex comme pour Xous, Trusty ou WASI (correctif 0015), puis deux essais en échec (résolution de « localhost », sans réseau), sautés et écrits dans `essais/exclusions.txt`. L'exécuteur retire `-Z unstable-options --format json`, que libtest refuse sans `RUSTC_BOOTSTRAP` dans l'environnement du programme essayé, et vide l'environnement de construction de `x.py` (compilateur, `LD_LIBRARY_PATH`) avant de construire l'image.
- **Aucun chemin de la machine de construction** dans les exécutables : sources de `silex-rt-std`, Basalte et Ardoise renommées dans la `std` de la chaîne, révision de LLVM retirée de la chaîne de version de `rust-lld` (qu'il écrivait dans chaque exécutable).
- **Coût mesuré** (12 cœurs, plafond de 24 Gio) : construction complète depuis l'archive en 1 395 s (23 min), dont LLVM 832 s, `rustc` et `std` environ 290 s, `cargo` 123 s ; mémoire : 8,9 Gio au plus pour les processus (11,1 Gio avec le cache de fichiers) ; disque : archive 231 Mio, sources 4,2 Gio, construction 8,5 Gio, total 12,9 Gio. Détail dans la conception de l'étape 5 (11.1).
- **`scripts/porte-chaine.sh`** : porte de la chaîne, locale (la CI garde la voie légère) : chaîne à jour, cible intégrée, exemples, scénarios avec et sans KVM, essais Rust et essais de `std` par `x.py`.
- Correctif 0013 : plus de fonctions mortes dans `sys/paths` (la chaîne refuse les avertissements). La porte ordinaire mesure `target` hors de `target/chaine`. L'exécuteur ne garde son dossier de travail qu'en cas d'échec (724 dossiers, 6 Gio, s'étaient accumulés : les noms des exécutables d'essai changent à chaque construction).
- Conception (étape 4 : 9.2, 9.5 ; étape 5 : 11.1), plan 5.1 (état, nouvelle numérotation), README à jour.

## 0.6.2 — 2026-12-16 · « L'horloge sur une machine lente »

La CI de 0.6.1 était rouge : sous Silex, l'exécutable `time` des essais de `std` ne finissait pas en 600 s sur l'exécuteur GitHub.

- **Cause** : l'essai `instant_monotonic_concurrent` lit l'horloge 40 millions de fois (8 fils × 5 000 000), et chaque `Instant::now()` est un appel au noyau (`clock_now`). Sur l'exécuteur de la CI (KVM imbriqué, KPTI actif sans PCID, d'après le journal de démarrage), chaque appel coûte plus de 15 µs. Reproduit ici sur un seul cœur (`taskset`) : 314 s pour ce seul essai sous émulation avec KPTI sans PCID (7,9 µs par lecture), contre 7 s avec KVM sans KPTI (0,18 µs). Les essais précédents (`instant_monotonic`, etc.) passaient. Ce n'est pas un défaut de `std` : les lectures restent justes et jamais en recul, elles sont seulement lentes.
- **Correction** : l'essai est sauté, avec cette raison écrite dans `essais/exclusions.txt`. Le même contrôle (8 fils, lectures jamais en recul) est repris à 20 000 lectures par fil dans `exemples/essais-std` (`instant_monotonic_across_threads`, 18 essais).
- **Demande amont A24** (Basalte) : une horloge monotone lisible sans appel au noyau, à la manière du vDSO : une page en lecture seule avec l'échelle et le décalage du compteur de cycles, et `clock_now` en repli.
- Conception (9.2, 9.5), plan 4.5, README et exigences amont à jour.

## 0.6.1 — 2026-12-16 · « Les essais de core, alloc et std »

Jalon 4.5 terminé, aux essais unitaires de `std` près (étape 5).

- **Essais de la bibliothèque de Rust sous Silex** (`scripts/bibliotheque.sh`, pris dans `rust-src` de la chaîne épinglée) : `coretests` (2 446 essais, 1 absent sous Silex : `printf` de la libc), `alloctests` (1 660) et les essais d'intégration de `std` (458, crate `stdtests` qui reprend les cibles d'essai du manifeste de `std` ; une ligne ajoutée, `#![feature(sync_poison_mod)]`, qui manque à `tests/sync/lib.rs` hors de `x.py`). Les essais unitaires de `std` demandent `x.py` (étape 5).
- **Crates ordinaires** ajoutées : `memchr` 2.8.3 (142 essais), `hashbrown` 0.17.2 (114), `regex` 1.13.2 (7, ceux de sa bibliothèque : ses essais d'intégration manquent à l'archive publiée), `regex-syntax` 0.8.12 (147), `serde_json` 1.0.154 (143). Hôte = Silex essai par essai.
- **Dépendances d'essai corrigées pour Silex**, localement, publiées nulle part (`essais/crates-corrigees.txt`, `toolchain/crates/`, appliquées par `[patch.crates-io]`) : `getrandom` 0.2.16, 0.3.4, 0.4.3 (ne connaissaient pas Silex : `compile_error!` vu, puis branche `rdrand` comme la `std` de Silex), `atty` 0.2.14 (aucun `is` hors Unix et Windows), `stacker` 0.1.25 (pile de secours par l'allocateur au lieu de `mmap`).
- **Écarts écrits** (`essais/exclusions.txt`) : essais `absent` (compilés sur l'hôte seulement, `cfg(unix)`) et `saute` (sautés des deux côtés : écriture de fichiers, réseau, chemin de l'exécutable, plus de 64 fils, essais qui supposent Windows hors Unix…), chacun avec sa raison. `scripts/essais.sh` refuse tout essai en échec sous Silex.
- **Défauts de `std` trouvés par ces essais et corrigés**, rouge vu dans `exemples/essais-std` : `env::temp_dir()` et `env::split_paths()` paniquaient (`TMPDIR` ou `/tmp`, listes à la Unix ; correctif 0013), `Instant::now() - durée` débordait dans la première minute de la machine (origine placée 2³² s avant le démarrage ; correctif 0014).
- **Plusieurs machines à la fois** : `scripts/essais-tous.sh --jobs <n>` (prérequis construits une fois), configurations `kvm`, `tcg`, `kvm-smp4`, `tcg-smp4` ; `scripts/essais.sh --smp <cœurs>`. Dans la porte : quatre machines, avec KVM sur 1 et 4 cœurs et sans KVM, 811 s pour les 12 crates.
- **Processeur émulé** : `pyrite-banc --processeur-emule <modèle>` (essai rouge puis vert) ; l'exécuteur prend `max` qui se dit Intel sans KVM, car `getrandom` refuse le `RDRAND` du `max` de QEMU, qui se dit AMD de famille 6 (les essais de `memchr` échouaient sans KVM).
- **Demande amont A23** (Basalte) : débit de journal accordé par le manifeste, ou canal de sortie propre à l'exécuteur d'essais ; le lanceur cadence encore sa sortie à 1 900 octets par seconde.
- Conception (9.2, 9.5, jalons), plan 4.5, README et exigences amont à jour.

## 0.6.0 — 2026-12-16 · « Des essais Rust sous Silex »

Jalon 4.5, en partie : `cargo test` d'une crate tourne sous Silex.

- **Exécuteur** `scripts/silex-run.sh`, le `runner` de Cargo pour x86_64-unknown-silex : image de démarrage avec `ardoised`, `pyrite-lanceur` et l'exécutable d'essai (`test`), démarrée sous QEMU (avec ou sans KVM, `PYRITE_SANS_KVM=1`) ; code de sortie de l'essai rendu à Cargo. `scripts/std.sh <crate> --test [arguments]` construit les essais pour la cible (la crate `test` vient avec `-Zbuild-std`).
- **`pyrite-lanceur`** (exemples/lanceur) : reçoit les arguments dans sa section `.pyrite_args` (écrite par `objcopy`), lance l'essai en lui transmettant journal et fichiers, recopie sa sortie au journal au débit du noyau (2 Kio par seconde : sans cadence, des lignes étaient perdues), annonce `pyrite-run: exit <code>` (101 pour une faute ou une mise à mort).
- **`pyrite-banc --relais <service>`** : rend les lignes du service sur la sortie standard et finit avec le code annoncé (101 sinon). Logique pure `relayed` essayée d'abord en rouge (trois essais), puis en vert.
- **Comparaison hôte = Silex** (`scripts/essais.sh`) : `cargo test --release --tests` sur l'hôte puis sous Silex, mêmes issues essai par essai. Vert avec et sans KVM pour `exemples/essais-std` (15 essais : collections, formatage, `io`, `fs`, fils, verrous, canaux, variables locales, temps, `env`, `process::id`, `catch_unwind`, `should_panic`, `ignore`), `smallvec` 1.16.6 (63), `either` 1.19.0 (8), `fnv` 1.0.7 (1), crates de crates.io posées par `scripts/crates.sh` (sommes SHA-256 de essais/crates.txt, licences MIT ou Apache-2.0). Un essai en échec voulu (`--ignored`) rend `FAILED` et 101.
- **Défaut de `std` trouvé par ces essais et corrigé** : `Path::is_absolute` était faux pour tout chemin sous Silex (rouge vu : `env_vars_and_args`), d'où `std::path::absolute` et la jonction des chemins faussés ; correctif `0012-silex-chemins-absolus.patch`.
- **Porte** : les essais Rust sous Silex avec et sans KVM et l'échec voulu y entrent ; le lanceur passe les contrôles d'exécutable.
- **Pas encore** : `coretests`, `alloctests`, essais de `library/std`, `regex`, `serde_json`, `memchr`, `hashbrown` (dépendances d'essai lourdes, `getrandom`), machines en parallèle, essais de documentation (plan 4.5, état).
- README, conception (9.2, 9.5 nouvelle, jalons), plan 4.5 (état) à jour.

## 0.5.1 — 2026-12-16 · « Transmettre le journal et les fichiers »

- **Basalte `d28feb5` (0.13.0) épinglé** (`basalte.rev`) : il publie A21 (`rustc-dep-of-std` sur `basalte-bootimg`) et A22 (`log+give`, `endpoint:<service>+give`). Le correctif provisoire `toolchain/amont/basalte-0001-bootimg-rustc-dep-of-std.patch` est retiré ; `std` se construit sur la copie intacte de Basalte.
- **Journal et fichiers transmis** : le manifeste de `std-process` déclare `log+give` et `endpoint:fs+give` ; l'enfant reçoit `log` et `fs` et écrit lui-même au journal (`inherited line, own log: yes`) et lit `Ardoise.txt` par un chemin relatif à son dossier `/Documents` (`relative read`). Aucun changement de `std` : elle ne donnait déjà que les poignées qu'elle peut donner.
- **Scénario `std-process-relais`** (nouveau, avec et sans KVM) : les mêmes programmes, journal et fichiers déclarés sans `+give` ; l'enfant n'a pas de fichiers (`no files`) et sa sortie héritée passe par le relais du parent (`own log: no`). `scenario.sh` accepte une variante qui reprend le programme d'un autre scénario.
- Espace de noms (`CommandExt::namespace` sur `Loader::spawn_in`) : pas dans cette version, il attend Ardoise 0.16.0.
- README, conception (9.4, jalons), plan 4.4, exigences amont (A21, A22 fournies ; A4 en forme) à jour.

## 0.5.0 — 2026-12-16 · « Lancer un programme »

Jalon 4.4 : processus, tuyaux, `std::os::silex`, sur Basalte 0.12.0.

- **Basalte `58998cf` (0.12.0) épinglé** (`basalte.rev`) : bloc de lancement, chargeur `basalte_sys::spawn` (fonctionnalité `spawn`), relais de faute (A19), compte des cœurs (A18), identifiant de processus.
- **Départ** : `silex_rt_std::sys::start` lit le bloc de départ et le bloc de lancement ; journal, service de fichiers et image de démarrage viennent d'une capacité ou d'une poignée nommée (`log`, `fs`, `boot`).
- **Environnement réel** : `env::args` (le premier : le nom du programme), `env::vars`/`var` modifiables par `set_var`/`remove_var` (table du processus), `current_dir`/`set_current_dir` (vérifié auprès du service de fichiers), chemins relatifs de `std::fs` pris depuis le dossier courant, `process::id` (identifiant du noyau), `available_parallelism` (`system_info`, 1 cœur aujourd'hui). Un service lancé par `init` garde des arguments et un environnement vides et `/` pour dossier.
- **Relais de faute** : chaque fil a une pile de secours (16 Kio pour le fil initial, 4 pages dans la place d'un fil créé) et son relais (`thread_set_fault_handler`). Une faute de page dans une garde de pile écrit `thread '<nom>' has overflowed its stack` et `fatal runtime error: stack overflow, aborting`, puis `abort` ; une autre faute est écrite au journal puis refaite, et le parent voit la faute. `std-pile` attend désormais ces deux lignes.
- **`std::process::Command`** : programme nommé dans l'image de démarrage ou chemin lu par `std::fs` ; `spawn`, `status`, `output`, `wait`, `try_wait`, `kill`, `id` ; arguments, environnement et dossier par le bloc de lancement ; quota de l'enfant pris sur celui du parent (16 Mio par défaut) ; code de sortie, faute (vecteur, adresse) ou mise à mort. Un lancement à la fois sous un verrou. Erreurs du noyau et du chargeur rendues en `io::Error`, jamais de panique.
- **Tuyaux** : anneau de 64 Kio dans une `Memory` partagée et deux notifications (« données », « place »), conception de Basalte ; `silex_rt_std::ring` essayé sur l'hôte et sous Miri (bouclage, fin de fichier, lecteur fermé, en-tête hostile, producteur et consommateur concurrents ; rouge vu d'abord : positions près du maximum, corrigé par un calcul modulo 2⁶⁴ ; deux mutations rejetées). Fin de fichier à la fin normale de l'écrivain ; le bout du parent voit la mort de l'enfant (attente bornée à 50 ms) : fin de fichier après les données, `BrokenPipe` en écriture. `Stdio::piped()`, `null()`, `inherit()` ; `stdin` d'un enfant lit son tuyau.
- **Sortie héritée relayée** : `init` ne donne ni `log` ni `endpoint:` avec `DUPLICATE` (A22) ; un service ne peut donc pas les donner à un enfant. La sortie héritée d'un enfant passe par un tuyau qu'un fil du parent recopie vers sa propre sortie ; le relais de faute d'un enfant sans journal écrit au tuyau de `stderr`.
- **`std::os::silex`** (instable, `silex_ext`) : `io::RawHandle`, `AsRawHandle` pour `Child`, `env::named_handle`, `process::CommandExt::{grant, quota}`, `process::ExitStatusExt::{fault, killed}`.
- **Correctif** `0011-silex-processus-tuyaux-lancement.patch` ; `0001`–`0010` inchangés. Correctif provisoire `toolchain/amont/basalte-0001-bootimg-rustc-dep-of-std.patch` (A21) appliqué par `scripts/basalte.sh` à la copie de Basalte seulement.
- **Scénario `std-process`** (avec et sans KVM) : `std-process` lance `std-enfant` (dans l'image de démarrage, absent du manifeste) : arguments, environnement, dossier `/Documents`, `stdin`/`stdout`/`stderr` en tuyaux, code 7 ; 1 Mio aller-retour par `cat` ; faute de l'enfant (vecteur 14 à 0x10) ; débordement de sa pile (`thread 'main' has overflowed its stack`) ; sortie héritée relayée ; `Stdio::null` ; `kill` (fin de fichier, `BrokenPipe`) ; programme absent (`NotFound`). `Command::output()` d'un programme trivial : 0,24 ms avec KVM, 6,3 ms sans. `std-fils` lit `available_parallelism`. `scenario.sh` embarque les enfants d'un scénario.
- **Non pris en charge** (conception, 9.2) : espace de noms (A4), fichiers et journal chez l'enfant d'un service (A22), `Stdio::from(File)` et tuyau d'un enfant vers un autre, `io::pipe()`, `home_dir`, `temp_dir`, `current_exe`.
- **Demandes amont** : A21 (`rustc-dep-of-std` sur `basalte-bootimg`), A22 (`log` et `endpoint:` donnables) ; A18 et A19 fournies.
- README, conception (9.2, 9.4 nouvelle, jalons), plan 4.4 (état), exigences amont à jour.

## 0.4.0 — 2026-12-16 · « Plusieurs fils »

Jalon 4.3 : fils, variables locales, verrous, déroulement, aléa.

- **Fils** (`thread::spawn`, `Builder`, `join`, `scope`, noms, `park`/`unpark`) : chaque fil a sa place de 64 Mio d'adresses à partir de 1 Tio — page de garde jamais projetée, pile (256 Kio par défaut), bloc des variables locales, tampon de messages à lui — dans une seule `Memory` projetée par la poignée du processus lui-même ; `thread_create` avec `FS` déjà posé, notification de fin attendue par `join`. 64 fils vivants au plus (`ResourceBusy` au-delà), pile trop grande `InvalidInput`, quota épuisé `OutOfMemory` : jamais de panique. Logique pure (`silex_rt_std::threads` : disposition des places, à qui est chaque place) essayée sur l'hôte et sous Miri, accès concurrents compris.
- **Places réemployées** : le noyau rend la mémoire d'un objet détruit par pas bornés à chaque battement ; 200 créations rapprochées épuisaient le quota (rouge vu sous QEMU : `OutOfMemory` au 169ᵉ fil). Une place libre garde la projection de son dernier fil pour le suivant ; un `JoinHandle` lâché détache la place, rendue par une création suivante une fois le fil fini. Constat écrit pour Basalte (A20).
- **`thread_local!` natif** : la cible a `has-thread-local` (modèle `local-exec`) ; le bloc du fil initial est celui du chargeur de Basalte (A3), celui de chaque fil créé est écrit par `std` à la même disposition (`silex_rt_std::tls`, comparée à `basalte-elf` pour toutes les formes de segment ; une mutation de l'écart est rejetée), `.tdata` recopiée de l'image chargée, `fs:8`/`fs:16` recopiés. Destructeurs à la fin de chaque fil créé.
- **Verrous** : `Mutex`, `Condvar`, `RwLock`, `Once`, `park` prennent les variantes *futex* de `std` (`sys/pal/silex/futex.rs` : `futex_wait` à échéance absolue jamais nulle, seule l'échéance rend faux ; `futex_wake`) ; aucun appel au noyau hors contention ; `Mutex` non contesté mesuré à 13 ns sous KVM.
- **Déroulement** (`panic = unwind`) : la cible le prend par défaut, la crate `unwinding` (comme Xous) lit `.eh_frame_hdr` à `fs:8` ; `catch_unwind`, destructeurs pendant le déroulement, panique d'un fil rendue par `join`, `Mutex` empoisonné ; panique dans un destructeur pendant un déroulement → `abort`. Rouge vu d'abord (`failed to initiate panic, error 5` : le chercheur de tables n'était posé que sous `panic-unwind`, que `-Zbuild-std-features` retire), puis vert. Les exemples restent en `panic = abort`, sauf `std-unwind`.
- **Fichiers depuis plusieurs fils** : chaque fil appelle le service par son propre tampon de messages.
- **Aléa** : clés de `HashMap` sur `rdrand` (repli : compteur de cycles), différentes d'un fil à l'autre (scénario).
- **Correctifs** `0009-silex-fils-verrous-variables-locales.patch` et `0010-silex-deroulement.patch` ; `0001`–`0008` inchangés.
- **Défaut corrigé dans `scripts/std.sh`** : Cargo ne reconstruit pas les crates de `-Zbuild-std` quand leurs sources changent ; une modification de `silex-rt-std` seule n'entrait pas dans `std` (vu en mettant au point les places). Les objets de la cible sont jetés quand `silex-rt-std`, les révisions épinglées ou la cible changent.
- **Scénarios** : `std-fils` (sur 1 et 4 cœurs), `std-unwind`, `std-pile` (débordement de pile → faute sur la page de garde, processus terminé, jamais la ligne d'après) ; `std-hello` rejoint un fil. `pyrite-banc --smp <n>`, `scenario.sh --smp <n>`. La porte exige un `PT_TLS` et le premier segment à l'adresse 0.
- **Non pris en charge** (conception, 9.2) : `available_parallelism` (A18), ligne `has overflowed its stack` (A19), destructeurs des variables locales du fil initial.
- README, conception (9.2, 9.3 nouvelle, jalons), plan 4.3 (état), exigences amont (A3 employé, A18, A19, A20), `NOTICE` (`unwinding`) à jour.

## 0.3.1 — 2026-12-16 · « Une ligne est une ligne »

- **Ardoise `819997f` (0.14.1) épinglée** (`ardoise.rev`) : elle publie la fonctionnalité `rustc-dep-of-std` sur `ardoise-proto` (exigence A16) ; le correctif provisoire `toolchain/amont/ardoise-0001-rustc-dep-of-std.patch` est retiré, `std` se construit sur la copie intacte. Ardoise et Pyrite épinglent désormais le même Basalte (`f033be2`).
- **Défaut corrigé** : une ligne écrite en plusieurs morceaux (`eprintln!` n'est pas tamponné : `eprintln!("FAILED {why}")` fait trois écritures) donnait plusieurs lignes du journal (`std: FAILED ` puis le message, vu en 0.3.0). `silex-rt-std` garde désormais la ligne en cours de chaque flux (`line::LineBuffer`, sans allocation) et n'envoie au journal que des lignes finies ; un reste sans saut part au `flush` ou à la fin du processus (`exit`, `abort`), sans jamais attendre un verrou tenu. Correctif `toolchain/patches/0008-silex-journal-lignes-entieres.patch` (`stdout` et `stderr` passent leur flux et vident au `flush`). Essais de l'hôte et Miri : découpages quelconques donnent les mêmes lignes ; scénario `std-hello` : `std: bye from stderr`, écrite en trois morceaux, arrive en une ligne.
- **Défaut corrigé** : `cargo doc` de `silex-rt-std` signalait deux liens cassés (`sys`, absent de l'hôte ; `line`, module et macro). Corrigés, et la porte construit désormais cette documentation pour l'hôte et pour la cible, avertissements refusés.
- README, conception (É4, 9.2), exigences amont, `NOTICE` à jour.

## 0.3.0 — 2026-12-16 · « Lire un fichier »

Jalon 4.2, en partie : la `std` de Silex lit les fichiers du service d'Ardoise.

- **`std::fs` en lecture seule** (correctif `toolchain/patches/0007-silex-fichiers-lecture-seule.patch`, `sys/fs/silex.rs`) sur le service de fichiers que le manifeste donne au processus (sa première capacité `endpoint:`), protocole `SFS1` d'Ardoise : `File::open` en lecture, `read`, `read_exact`, `seek`, `metadata` (genre, taille, `modified`), `read_dir`, `exists`, `canonicalize`. La racine `/` et le dossier courant sont le sous-arbre que le service donne ; `..` au-delà → `NotFound`, sans qu'aucune demande ne parte. Toute écriture (`create`, `write`, `rename`, `remove`, `create_dir`, `copy`, droits, dates, liens) rend `Unsupported` ; sans service, tout rend `Unsupported`. Chaque refus du service devient l'`ErrorKind` de même sens ; une réponse hors protocole `InvalidData`, un service mort une erreur : jamais de panique.
- `silex-rt-std` : module `fs` (chemins de `std` vers le sous-arbre, erreurs, client du protocole sur `ardoise-proto`), essayé sur l'hôte et sous Miri contre un faux service au vrai codage du protocole — honnête, qui ne fait pas avancer une liste, qui rend plus qu'on ne demande, mort ; `sys::files` et `KernelLink` : l'appel `call` sur la capacité `endpoint:` (droit `SEND`), données dans le tampon de messages du fil initial.
- **Ardoise `3b2e652` (0.13.0) épinglée** (`ardoise.rev`, `scripts/ardoise.sh`) : `std` y prend `ardoise-proto`, et le scénario y construit `ardoised` contre le Basalte et le Quartz qu'Ardoise épingle. `ardoise-proto` n'a pas de fonctionnalité `rustc-dep-of-std` : correctif provisoire `toolchain/amont/ardoise-0001-rustc-dep-of-std.patch`, appliqué à la copie seulement ; demande amont A16.
- Arguments et environnement : vides, proprement — le bloc de départ d'un service ne les porte pas (bloc de démarrage de Silex, jalon 3.1).
- **Scénario `std-fs`** (`exemples/fichiers`, `essais/std-fs.silex`) : `ardoised` et un programme `std` qui lit `/Bienvenue.txt` par `std::fs::read_to_string`, liste `/` (`Bienvenue.txt Documents/ Images/`), lit des métadonnées, se déplace et lit, se voit refuser l'écriture, la sortie du sous-arbre, un fichier absent et la liste d'un fichier, canonise un chemin, et mesure un `sleep(10 ms)` (au moins 10 ms, moins d'une seconde ; 16,2 ms mesurées sous KVM, 23,8 ms sans). Rouge sans le correctif 0007 (`read_to_string: … (Unsupported)` au journal), vert avec ; avec et sans KVM.
- `std-hello` passe de 149 à 181 Kio (le code des fichiers, appelé par son essai `Unsupported`), `std-fs` 203 Kio, sous la cible de 400 Kio.
- Exigences amont : A16 (Ardoise, `rustc-dep-of-std` sur `ardoise-proto`) et A17 (désigner le service de fichiers d'un client, à préciser) ajoutées.
- README, conception (É4, 9.2 et jalons), plan 4.2, exigences amont, `NOTICE` à jour.

## 0.2.1 — 2026-12-16 · « L'heure sans panique »

Basalte 0.11.0 épinglé, le banc commun de Grès, et la `std` qui ne panique plus sur le temps.

- **Basalte `f033be2` (0.11.0) épinglé** (`basalte.rev`) : il publie la fonctionnalité `rustc-dep-of-std` (exigence A8) et accepte `PT_TLS` (A3, pas encore employé). Le correctif provisoire `toolchain/amont/basalte-0001-rustc-dep-of-std.patch` et la copie corrigée `target/basalte-std` sont retirés : `std` prend `basalte-sys` dans la copie épinglée intacte (`target/basalte`).
- **Défaut corrigé** : `Instant::now`, `SystemTime::now`, `thread::sleep` et `process::id` paniquaient (« time not implemented on this platform », vu sous QEMU avant le correctif). Nouveau correctif `toolchain/patches/0006-silex-temps-sommeil-pid.patch` :
  - `Instant` sur l'horloge monotone du noyau (`clock_now`, aucune capacité), jamais en recul même si le noyau refusait une lecture ;
  - `SystemTime` sur son heure UTC ; `UNIX_EPOCH` si le chargeur ne l'a pas transmise ;
  - `sleep` par `futex_wait` avec échéance absolue sur un mot du processus (aucune capacité) : jamais de retour avant l'heure, un refus inattendu du noyau fait céder le cœur jusqu'à l'échéance ; `yield_now` par `thread_yield` ;
  - `process::id()` rend 0 : Basalte ne donne à un processus aucun numéro de lui-même (demande ajoutée au bloc de démarrage, `docs/exigences-amont.md`).
- `silex-rt-std` : module `time` (échéances saturées, une durée au-delà de l'horloge devient « aucune échéance »), essayé sur l'hôte et sous Miri ; `sys` : `monotonic_ns`, `utc_ns`, `sleep`, `yield_now`, chacun avec la capacité qu'il emploie.
- **Banc commun** : les scénarios QEMU sont démarrés et jugés par `pyrite-banc`, nouvel outil de l'hôte sur `gres-banc` (Grès v0.4.1, dépendance git au tag) ; `scripts/scenario.sh` ne compose plus que l'image. Lecture des options et jugement du journal (lignes attendues, interdites, code de sortie) essayés sur l'hôte et sous Miri.
- Scénario `std-hello` : une ligne de plus, `std: time: sleep 1 ms, Instant, SystemTime, process::id`.
- Intégration continue : `.github/workflows/ci.yml` joue la porte complète sans KVM (conteneur Arch Linux, QEMU et OVMF du système).
- Preuves : `std-hello` rouge avant le correctif (panique de `Instant::now` au journal), vert après ; `std-hello` et `std-panique` avec et sans KVM sur le banc commun ; porte verte.
- README, conception (É4, 9.1 et 9.2), exigences amont, `NOTICE` à jour.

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
