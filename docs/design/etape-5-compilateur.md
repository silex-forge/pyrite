# Pyrite — étape 5 de Silex : le compilateur Rust sur Silex (architecture)

Date : 2026-12-07 · Statut : approuvé le 2026-12-08 ; **mis à jour le
2026-12-09** (décisions de stratégie, ci-dessous) · Conception d'ensemble,
index et décisions transversales : dépôt Silex,
`docs/design/2026-12-07-silex-os-design.md` et `docs/design/README.md` ·
S'appuie sur : conception de l'étape 3 (dépôt Silex,
`docs/design/2026-12-07-silex-etape-3-fichiers-terminal.md`) et
[`etape-4-bibliotheque-standard.md`](etape-4-bibliotheque-standard.md) ·
Suite : étape 6, le bureau (dépôt Silex) · Étude :
[`../etude/faisabilite.md`](../etude/faisabilite.md) · Plans :
[`../plans/etape-5-0-regles-communes.md`](../plans/etape-5-0-regles-communes.md)
· Questions ouvertes : [`questions-ouvertes.md`](questions-ouvertes.md)

**Décisions du 2026-12-09** (étude de faisabilité, 4.3) : `rustc`
construit sur l'hôte pour la cible Silex, **lié statiquement**, avec
**Cranelift** pour seul générateur de code (ni LLVM ni C++ sur Silex) ;
éditeur de liens **`wild`** ; **assembleur maison** `silex-as` ; macros
procédurales chacune dans un **processus séparé sans aucune capacité** ;
**outil de construction maison** `sbuild` plutôt que `cargo`. La voie
« LLVM natif » est écartée (8). Coût accepté : code produit sur Silex
moins optimisé, `panic = unwind` expérimental pour ce que Cranelift
compile, et un contrôle par désassemblage que le noyau ne touche aucun
registre XMM (7.4). Questions tranchées par ces décisions : Q3, Q7, Q8,
Q9, Q15, Q16 (voir [`questions-ouvertes.md`](questions-ouvertes.md)).

Pyrite est le projet de la chaîne de compilation de Silex ; il porte
aussi la bibliothèque standard (étape 4). Silex est le système, Basalte
son noyau, Jaspe sa boîte à outils graphique.

Seconde moitié de l'ancienne étape 6 (« autonomie »). Ordre décidé par le
propriétaire : 1 (noyau), 2 (pilotes), 3 (fichiers et terminal),
4 (bibliothèque standard), **5 (compilateur)**, 6 (bureau), 7 (réseau). Priorités du propriétaire pour toute décision,
dans l'ordre : **sécurité, performance, légèreté, qualité, stabilité,
beauté** ; quand deux s'opposent, la première l'emporte et la décision le
dit. Un détail non vérifié est marqué « à vérifier ».

## 1. Intention

Que Silex se construise lui-même. À la fin de l'étape, on édite un
fichier dans le terminal texte de Silex, on le compile avec `rustc` qui
tourne sur Silex, on l'exécute ; puis **Silex construit Silex** : le
noyau, le chargeur et tout l'espace utilisateur, construits sur Silex,
démarrent. C'est la définition du **système minimal viable** (README de
Silex) : image de preuve (Cranelift) identique au bit près à celle
construite sur l'hôte ; image livrée (LLVM) construite sur l'hôte (7.3,
7.4).
Le bureau (étape 6) se développe ensuite sur Silex même.

## 2. Objectifs, non-objectifs, anti-objectifs

### Objectifs

- `rustc` hébergé sur Silex, avec le moteur de génération de code
  **Cranelift** (`rustc_codegen_cranelift`) pour seul générateur de code ;
  `rustc` lié statiquement ; éditeur de liens en Rust **`wild`** (MIT OR
  Apache-2.0, vérifié dans son `Cargo.toml`) ; assembleur maison
  **`silex-as`** ; macros procédurales, chacune dans un processus sans
  capacité.
- **`sbuild`**, outil de construction maison, compatible
  `Cargo.toml`/`Cargo.lock`, hors ligne, sur des sources vendues.
- Les outils de la boucle d'édition : éditeur de texte `edit` dans le
  terminal, `xtask` sur Silex.
- Entrée et sortie des sources par le disque de données.
- **Silex construit Silex**, prouvé par démarrage ; preuve de
  reproductibilité entre l'hôte et Silex.

### Non-objectifs

- Construire `rustc` lui-même sur Silex (il reste construit sur l'hôte,
  étape 4, route B).
- LLVM sur Silex (C++ : il faudrait une chaîne C++ et une `libc`). La
  voie « LLVM natif » (celle de Motor OS : LLVM, une `libc`, `libc++`
  natifs) a fait ses preuves ailleurs mais est **écartée, et n'est pas un
  repli** : elle importe une `libc` (non-objectif de l'étape 4 :
  « `libc` : aucune ») et plusieurs millions de lignes de C++.
- `cargo` sur Silex : il dépend sans option de `curl`, `libgit2` et `gix`
  (étude, 3.5) ; `sbuild` le remplace.
- Chargement dynamique de bibliothèques (ni `rt::dl`, ni `libloading`).
- Réseau, registre de crates, `git` (pas de réseau avant l'étape 7).
- Débogueur.

### Anti-objectifs

- Une couche POSIX générale pour faire tourner la chaîne d'outils.
- Une chaîne d'outils qui reçoit plus que son projet : `rustc` et `sbuild`
  ne voient que `/src` (le projet), `/toolchain` (en lecture seule),
  `/target` et `/cache`.

## 3. Architecture

```
  terminal texte (étape 3) ── shell ── run sbuild build  (quota : mémoire, cœurs, part)
                                        │ espace de noms : /src (rw), /toolchain (ro),
                                        │                  /target (rw), /cache (rw)
                               ┌────────▼────────┐
                               │     sbuild      │── lance (silex-spawn, espace de noms
                               └──┬───────┬──────┘   héritable, Q4)
                                  │       │ scripts de construction (build.rs)
                         ┌────────▼──┐ ┌──▼─────────┐
                         │   rustc   │ │   rustc    │ … (jusqu'à N tâches, 8)
                         │ Cranelift │ │ Cranelift  │
                         │ (statique)│ │            │
                         └──┬─────┬──┘ └────────────┘
                   lance    │     │ lance, pont proc_macro par tuyaux
                 ┌──────────▼┐  ┌─▼──────────────────┐
                 │   wild    │  │ macro procédurale  │ exécutable statique,
                 └─────┬─────┘  │ (un processus)     │ aucune capacité
                       │        └────────────────────┘
                       └── écrit /target/…/binaire (ELF)
  hôte (machine arrêtée) : xtask disk put/get ⇄ disque de données silexfs
```

## 4. Ce que la chaîne d'outils demande au-delà de l'étape 4

| Besoin | Réponse | État |
|---|---|---|
| Mémoire | `rustc` sur une crate moyenne : des centaines de Mio, jusqu'à quelques Gio pour les plus grosses (à mesurer) ; machine de développement QEMU à **8 Gio** et 8 processeurs ; quota de `sbuild` et de ses enfants : 6 Gio, pris sur le quota de la session du terminal | 8 Gio physiques vérifiés (Silex 0.2.13) |
| Pile | `rustc` grandit sa pile par la crate `stacker` (`psm`) ; `psm` a son assembleur x86-64 pour tout OS non Windows et `stacker` un repli par allocation (étude, 3.1) ; recommandation : port de `stacker`, pile du fil principal de 8 Mio + page de garde, **aucune** réservation de 256 Mio | ouvert : Q5 |
| `rustc` lié dynamiquement à `librustc_driver` | **décision : `rustc` construit statiquement pour Silex** (un seul binaire, `rustc_driver` en `rlib` par correctif de `crate-type` ; précédent : Motor OS) ; pas de repli par chargeur dynamique | décidé |
| Macros procédurales | **décision : chaque macro est un exécutable statique lancé dans un processus séparé sans aucune capacité** ; `rustc` lui passe les messages du pont `proc_macro` par deux tuyaux (précédent : Motor OS / Lorry). Aucun chargeur dynamique (`rt::dl` et le correctif de `libloading` sont abandonnés) ; une panique de la macro (compilée par Cranelift, donc en `panic=abort`) tue son processus, pas `rustc` | décidé ; protocole exact au jalon 5.3 |
| Fichiers projetés en mémoire (`memmap2` pour les métadonnées des crates) | correctif : lecture dans un tampon sur Silex | à vérifier dans `rustc_metadata` |
| Serveur de tâches (*jobserver*) entre `sbuild` et `rustc` | **décision : pas de serveur de tâches partagé** ; `sbuild -j N` borne les processus, chaque `rustc` garde le front-end à un fil (réglage par défaut de la stable, aucune option `-Z` : règle « stable seulement » amendée, étape 4, 9) et reçoit `-C codegen-units` selon N ; la crate `jobserver` compile déjà sa variante générique (`wasm.rs`) pour tout OS ni Unix ni Windows : aucun correctif si elle suffit | décidé ; correctif de `jobserver` ouvert : Q12 |
| Verrous de fichiers | `File::lock` rend `Unsupported` (étape 4) ; `sbuild` n'en dépend pas : **une seule construction à la fois par `/target`**, par création exclusive d'un fichier de verrou (exigence amont A5) et refus du shell | décidé |
| Outil de construction | **décision : `sbuild`**, pilote de construction maison qui lit `Cargo.toml` et `Cargo.lock` (espaces de travail, dépendances par chemin et vendues, fonctionnalités, profils, `build.rs`, `--target`) et lance `rustc` comme `cargo` le ferait. `cargo` n'est pas porté : il dépend sans option de `curl`, `libgit2` et `gix`, et Motor OS, qui a pourtant porté LLVM et une `libc`, ne l'a pas porté non plus. Raccourci du jalon 5.4 : plan de construction résolu par `cargo metadata` sur l'hôte | décidé |
| Assembleur en ligne (`asm!`, `global_asm!`) du noyau et du chargeur | Cranelift confie le texte assembleur à un assembleur externe ; **décision : `silex-as`**, assembleur maison, réduit au sous-ensemble x86-64 que le projet écrit (refus explicite du reste), sur l'encodeur de la crate `iced-x86` (MIT) | fait en 0.13.0 (11.6) |
| Script d'édition de liens du noyau (`linker.ld`, `--orphan-handling=error`) | `wild` : prise en charge des scripts à vérifier ; repli : `xtask` place les sections du noyau par une description en Rust et `wild` reçoit des options simples | à vérifier |
| Chargeur UEFI (PE/COFF) | `wild` produit de l'ELF ; **décision : `silex-pe`**, conversion ELF → PE32+ par `xtask` (sans dépendance), utilisée **aussi sur l'hôte** pour que les deux chemins soient identiques ; la cible du chargeur (`x86_64-unknown-uefi` produit du COFF que `wild` ne lit pas) reste à choisir | ouvert : Q6 |
| Horodatages des fichiers (`sbuild` reconstruit selon les dates) | silexfs garde création et modification en ns (étape 3, 8.3) | — |
| Environnement, dossier courant, processus, tuyaux | étape 4 | — |

## 5. Les outils de la boucle sur Silex

- **`edit`** : éditeur de texte du terminal (`std` + `silex-term`),
  sans mode : ouvrir, enregistrer, chercher, aller à la ligne, annuler,
  sélection au clavier, coloration minimale du Rust (mots-clés, chaînes,
  commentaires) ; UTF-8 ; localisé (étape 3, 14). Fichiers jusqu'à
  16 Mio.
- **`sbuild`**, **`rustc`**, **`wild`**, **`silex-as`** :
  livrés dans `/system/toolchain`, donnés en lecture seule.
- **`xtask` sur Silex** : il lance `sbuild` par `std::process::Command`
  (variable `CARGO`) ; ses étapes en Rust pur tournent sur Silex :
  construction, rastérisation des icônes, compilation des catalogues et
  du CLDR, jetons du thème, conversion `silex-pe`, assemblage de
  l'**arborescence de démarrage** (fichiers du chargeur, du noyau, de
  l'image initiale) et de l'image du disque de données.
  **Restent sur l'hôte** : QEMU (lancement, scénarios, captures,
  injection), OVMF, le dossier vvfat de la partition de démarrage, la
  vérification complète (`cargo xtask check`, et l'intégration continue
  une fois le dépôt publié, après l'étape 6), les versions livrées (7.4).
- **Échange avec l'hôte** : le disque de données `virtio-blk` que l'hôte
  lit et écrit **machine arrêtée** par `xtask disk put/get` (étape 3,
  8.1) ; un dossier `/exchange` dans l'arbre de l'utilisateur est la
  convention. Pas d'autre canal avant l'étape 7.
- Shell : `run --ns /src=user/projets/silex --ns /target=… sbuild build`
  (option `--ns` du shell, nouvelle à cette étape) ; un manifeste
  d'outil (`org.silex.toolchain`) déclare les quotas par défaut.

## 6. Modèle d'exécution

| Composant | Fils | État partagé et protection | Volontairement séquentiel | Mise à l'échelle ; sur un cœur | Tests de concurrence |
|---|---|---|---|---|---|
| `sbuild` | 1 fil d'ordonnancement + processus `rustc` en parallèle | graphe des unités, tenu par le seul fil d'ordonnancement | décision de ce qui est à reconstruire (empreintes, dates) : ordre déterministe | **`-j N` avec `N` = taille de réserve de `rt` (étape 3, 4.6) calculée sur le masque d'affinité et la part de processeur du quota**, jamais le nombre de cœurs de la machine ; mémoire : `sbuild` réduit `N` pour que `N × mémoire estimée d'un rustc` tienne dans son quota (estimation = maximum observé dans `/target`, 1 Gio au départ) ; un cœur : `N = 1` | construction du projet entier sous `-smp 1` et `-smp 8`, résultats identiques |
| `rustc` | front-end à un fil (le front parallèle de `rustc` reste désactivé : instable, à revoir par mesure) ; génération de code Cranelift en parallèle par unité de code, `codegen-units` = part du `N` de `sbuild` | celui de `rustc` (ses propres verrous, sur N18) | front-end | parallèle par unités de code ; un cœur : correct | tests de `rustc` (`ui`, une sélection) sous `-smp 4` |
| `wild` | parallèle par sa conception (à vérifier) ; borné par la même réserve | celui de `wild` | — | — | binaires comparés à ceux de l'hôte (7.3) |
| `edit` | 1 | aucun | tout | — | — |
| macro procédurale | 1 processus par macro, sans capacité, entrées et sorties par deux tuyaux | aucun (messages du pont `proc_macro`) | une requête à la fois | autant de processus que de `rustc` qui en demandent, dans le quota de la construction | protocole testé sur l'hôte et sous Miri ; panique d'une macro → erreur de compilation, `rustc` survit |

Les quotas sont la seule borne : une construction ne peut pas affamer le
reste du système (part de processeur, N13 ; mémoire, quota de pages ;
priorité « applications », N16) ; le terminal reste réactif pendant une
construction (preuve 5.4).

## 7. Silex construit Silex

### 7.1 Ce qui est construit

Sur Silex, par `xtask build --target-all`, depuis les sources copiées sur
le disque de données : le noyau (`x86_64-unknown-none`), le chargeur
(par `silex-pe` ; cible : Q6), tout l'espace utilisateur
(`x86_64-unknown-silex`), avec `rustc` + Cranelift + `wild` + `silex-as`
hébergés sur Silex. L'arborescence de démarrage produite est écrite dans
`/exchange/boot`.

### 7.2 La preuve par démarrage

La machine est arrêtée ; l'hôte extrait `/exchange/boot` (`xtask disk
get`), en fait le dossier vvfat d'une nouvelle machine QEMU et y joue le
scénario de fin de l'étape 3 (`stage3`) et ceux de l'étape 4. QEMU ne
tourne pas dans Silex : cette étape-là reste sur l'hôte.

### 7.3 Ce que cela prouve, ce que cela ne prouve pas

- **Prouve** : Silex contient tout ce qu'il faut pour se reproduire
  (autonomie) ; c'est aussi un test de charge très fort du noyau, de
  `fs`, des processus, des fils, de la mémoire et de `std`.
- **Ne prouve pas** que les binaires sont « plus justes » : un même
  compilateur à la même version, avec le même moteur, produit le même
  genre de binaire où qu'il tourne. **Recompiler sur Silex n'est pas
  nécessaire à la correction** ; c'est la preuve d'autonomie. Cela ne
  prouve rien non plus contre un compilateur piégé (« trusting trust ») :
  la chaîne vient de l'hôte.
- **Reproductibilité** : les mêmes sources, construites par la même
  version de `rustc` avec **Cranelift** et `wild`, avec les mêmes options
  (`--remap-path-prefix`, `codegen-units` fixé, `SOURCE_DATE_EPOCH`,
  ordre des entrées trié), sur l'hôte Linux et sur Silex, donnent des
  **binaires identiques au bit près**, ou chaque différence est expliquée
  par `xtask repro-diff` (section par section) et corrigée ou documentée.
  La comparaison n'a de sens qu'à moteur égal : Cranelift contre
  Cranelift. **Ce qui est comparé, en clair** : l'image de preuve
  (Cranelift) est identique au bit près entre l'hôte et Silex ; l'image
  livrée (LLVM) est construite sur l'hôte (7.4) et n'entre pas dans la
  comparaison.

### 7.4 Versions livrées : LLVM ou Cranelift

Cranelift optimise moins que LLVM (à vérifier par la mesure de 5.7).
**Décision : les versions livrées restent construites sur l'hôte avec
LLVM** (performance, priorité 2, avant légèreté et qualité de la
chaîne). La sécurité (priorité 1) ne départage pas : les deux chaînes
viennent du même `rustc` construit sur l'hôte (7.3), et « une seule
chaîne » est un gain de simplicité, pas de confiance ; si une protection
appliquée par l'une manquait à l'autre (sondes de pile, par exemple — à
vérifier pour Cranelift), la sécurité l'emporterait sur la performance.

**Le noyau compilé par Cranelift** : la cible `x86_64-unknown-none` est à
flottants logiciels, sans SSE ni zone rouge, alors que cg_clif déclare
toujours `sse`/`sse2` sur x86-64. Un noyau qui touche un registre XMM
corrompt l'état d'un fil utilisateur : c'est une affaire d'intégrité, pas
de performance. **Décision** : contrôle permanent `xtask check-codegen`,
qui désassemble (crate `iced-x86`) le texte du noyau et du chargeur et
refuse toute instruction MMX/SSE/AVX et tout accès sous `rsp` dans un
gestionnaire d'interruption, exécuté sur l'hôte **dès le jalon 5.1** sur
un noyau construit par cg_clif, puis sur Silex en 5.6. En cas d'échec :
correctif de cg_clif (fonctions de la cible respectées), ou proposition
au propriétaire de limiter la preuve 5.6 à l'espace utilisateur (noyau et
chargeur construits par l'hôte) — la preuve d'autonomie est diminuée,
jamais la sécurité.

**`panic = unwind`** : `rustc`, construit par LLVM sur l'hôte, déroule
normalement. Ce que Cranelift compile **sur Silex** est en `panic=abort`
par défaut (déroulement de cg_clif expérimental) : coût accepté. Le
déroulement expérimental est essayé au jalon 5.5 ; à défaut, `sbuild
test` exécute chaque test `#[should_panic]` dans un processus à part
(sans option instable : à vérifier).
Les images construites sur Silex par Cranelift sont des artefacts de
preuve. On consigne à chaque jalon (CHANGELOG) la comparaison LLVM /
Cranelift (temps de démarrage, latences des scénarios, taille des
binaires). Si Cranelift reste à moins de 10 % sur toutes ces mesures,
les versions livrées passent à la construction sur Silex (gain : une
seule chaîne à tenir) — décision mécanique, sur mesure.

## 8. Ce que cette étape demande au noyau

Aucun appel système nouveau : N17 (TLS), N18 (attente par adresse), N13,
N14 (quotas de processeur). La mémoire physique de 8 Gio est prise en
charge par l'allocateur de trames et les tables du jalon 1.2 sans
changement (scénario `big-memory`, Silex 0.2.13). **Mais** le jalon 1.5
est livré et borne un processus à 4 096 projections d'au plus 2 Mio
chacune (8 Gio au plus, moins la fragmentation) : la fusion des
projections contiguës est demandée à Basalte (exigence amont A2, jalon
1.8 ; voir Q10). Les autres exigences envers Basalte et les étapes 2 et 3
sont dans [`../exigences-amont.md`](../exigences-amont.md).

## 9. Sécurité

- La chaîne d'outils ne reçoit que l'espace de noms de son projet ; une
  macro procédurale ou un `build.rs` malveillant (code exécuté à la
  construction) n'a que ces capacités, dans les quotas de la
  construction — **pas le dossier de l'utilisateur, pas le réseau**.
- Une macro procédurale s'exécute dans un processus **sans aucune
  capacité** : elle ne reçoit que ses messages par deux tuyaux, ne voit
  ni `/src`, ni `/target`, ni le réseau ; elle ne peut que mal répondre.
  Aucun chargement dynamique : aucune page n'est jamais à la fois
  inscriptible et exécutable.
- Les binaires construits sur Silex ne sont pas exécutés sans
  autorisation de plus que les autres programmes non installés
  (`run --dev`, étape 3).
- Code tiers de la chaîne (`rustc`, Cranelift, `wild`, `iced-x86`,
  `stacker`/`psm`, `memmap2`, `jobserver`, crates vendues) : espace utilisateur seulement, licence permissive
  vérifiée avant 5.1 (aucune licence à réciprocité), version figée,
  chaque crate listée et relue dans `docs/dependencies.md` comme toute
  dépendance tierce (étape 6, 7.6).

## 10. Cibles mesurables

| Mesure | Cible |
|---|---|
| `rustc hello.rs` (Cranelift + `wild`) sur Silex | < 1 s sous KVM |
| Construction de tout l'espace utilisateur sur Silex, 8 cœurs, 8 Gio | < 3 × le temps de la même construction Cranelift sur l'hôte (à mesurer) |
| Mémoire de pointe d'une construction de l'espace utilisateur | < 6 Gio (quota) |
| Latence de frappe dans le terminal pendant la construction | p99 < 16 ms |
| Différences de reproductibilité inexpliquées | 0 |

## 11. Jalons

Versions de Pyrite : l'étape 4 finit à 0.6.0 ; le jalon 5.N donne
0.(6+N).0 dans le découpage d'origine. Le jalon 5.1 s'étend en fait sur
plusieurs versions (0.7.0 : la chaîne croisée ; 0.8.0 : `rustc` sur
Silex) : les numéros des jalons suivants sont décalés d'autant. Chaque jalon a son plan dans [`../plans/`](../plans/) (règles
communes : [`etape-5-0-regles-communes.md`](../plans/etape-5-0-regles-communes.md)).

| Jalon | Version | Contenu | Preuve principale |
|---|---|---|---|
| [5.1](../plans/etape-5-1-rustc-construit-sur-l-hote.md) | 0.7.0 | `rustc` pour Silex construit sur l'hôte (statique, Cranelift seul) ; `wild` choisi et éprouvé ; `silex-pe` ; noyau construit par cg_clif sous `check-codegen` ; rapport d'étude chiffré | scénario `rustc-version` : `host: x86_64-unknown-silex`, aucune trace de LLVM ; `clif-kernel` sur l'hôte : le noyau construit par cg_clif démarre et passe `check-codegen` |
| [5.2](../plans/etape-5-2-hello-world-sur-silex.md) | 0.8.0 | `rustc` + Cranelift + `wild` sur Silex, sans macros procédurales | scénario `hello-on-silex` : `rustc hello.rs` puis `./hello` → `Bonjour depuis Silex, compilé sur Silex` ; temps consigné |
| [5.3](../plans/etape-5-3-macros-assembleur-edit.md) | 0.9.0 | macros procédurales en processus sans capacité ; `silex-as` ; `edit` | scénario `proc-macro` : une crate qui dérive `serde::Serialize` (vendue) se compile et s'exécute ; `edit` ; `asm-on-silex` |
| [5.4](../plans/etape-5-4-sbuild-premier-crate-du-noyau.md) | 0.10.0 | `sbuild`, `build.rs`, espaces de travail, quotas ; premier crate `no_std` du noyau construit sur Silex | `sbuild-build` : un projet de 3 crates avec `build.rs` et dépendances vendues ; latence du terminal p99 < 16 ms pendant la construction ; refus au-delà du quota mémoire (`quota.memory`) |
| [5.5](../plans/etape-5-5-xtask-espace-utilisateur.md) | 0.11.0 | `xtask` sur Silex ; tout l'espace utilisateur ; tests des crates de logique | `xtask-on-silex` : `xtask build --user` ; `sbuild test` des crates pures passe sur Silex |
| [5.6](../plans/etape-5-6-silex-construit-silex.md) | 0.12.0 | **Silex construit Silex** : noyau, chargeur (`silex-pe`), espace utilisateur | `self-host` : construction sur Silex → `/exchange/boot` → l'hôte démarre cette arborescence → scénarios `stage3` et `std-tests` réussis |
| [5.7](../plans/etape-5-7-reproductibilite-llvm-cranelift.md) | 0.13.0 | Reproductibilité et comparaison LLVM / Cranelift | `repro` : empreintes SHA-256 de l'image de preuve identiques entre l'hôte (Cranelift) et Silex, ou liste vide de différences inexpliquées par `xtask repro-diff` ; mesures de 7.4 consignées |

**Point de décision du jalon 5.1** : si le `rustc` statique sans LLVM
n'est pas obtenu dans le délai fixé (seuil à fixer, Q18 de
[`questions-ouvertes.md`](questions-ouvertes.md)), on ne bascule pas vers
LLVM natif (écarté, 2) mais vers l'ordre B du README de Silex (2.3 : bureau
en compilation croisée depuis l'hôte, sans changement de code) et le
propriétaire en est informé.

À la fin de l'étape : Silex est un **système minimal viable** — il se
construit lui-même.

### 11.1 La chaîne croisée (0.7.0)

Préalable du jalon 5.1, livré en 0.7.0 (`scripts/chaine.sh`) : Rust
1.96.0 reconstruit par `x.py` **pour l'hôte**, avec la cible
`x86_64-unknown-silex` intégrée et la `std` de Silex, lié à rustup sous
le nom `pyrite`. Il remplace la voie légère de l'étape 4 (conception de
l'étape 4, 9.1) pour qui veut une chaîne sans `RUSTC_BOOTSTRAP` ; la
voie légère reste celle de la CI. Rien ici ne tourne encore sur Silex.

- **Sources** : l'archive officielle `rustc-1.96.0-src.tar.xz` (somme
  SHA-256 écrite dans le script), qui porte LLVM et les crates vendues :
  la construction ne télécharge que l'archive et le compilateur
  d'amorçage (1.95.0) de `x.py`.
- **Correctifs du compilateur** (`toolchain/compilateur/`, un fichier,
  six fichiers touchés) : la cible (`spec/targets/x86_64_unknown_silex.rs`,
  `Os::Silex`) ; `bootstrap` (cible absente du compilateur d'amorçage,
  pas de compilateur C, `compiler-builtins-mem`, `rust-lld` lié
  directement) ; `rustdoc` (nom du système). Les correctifs de `library/`
  sont ceux de la voie légère (`toolchain/patches/`).
- **Réglages** (`toolchain/bootstrap.toml`) : LLVM construit depuis ses
  sources pour X86 seul (`download-ci-llvm` refusé : les artefacts
  de la CI de Rust ne restent servis que quelques mois), sans révision dans ses chaînes de version (sinon `rust-lld`
  l'écrit dans chaque exécutable) ; `rust-lld` ; `cargo` lié à ses
  bibliothèques natives construites depuis leurs sources (l'OpenSSL de
  l'hôte, 4.x, est trop récent pour `openssl-sys`) ; avertissements
  refusés ; canal `stable` (celui de l'archive) : un programme ne peut
  rien demander d'instable, d'où `std::os::silex` stable dans la `std`
  de Pyrite.
- **Coût mesuré** (construction complète depuis l'archive, 12 cœurs,
  plafond de 24 Gio) : 1 395 s (23 min) en tout, dont LLVM 832 s, LLD
  57 s, `rustc` et `std` de l'étape 1 environ 290 s, `cargo` 123 s ;
  mémoire : 8,9 Gio au plus pour les processus (11,1 Gio avec le cache de
  fichiers du groupe de contrôle) ; disque : 12,9 Gio (archive 231 Mio,
  sources dépaquetées 4,2 Gio, construction 8,5 Gio, dont LLVM 3,4 Gio).
  Un changement de correctif de `library/` : 79 s (sources recopiées
  par `rsync --checksum`, seul ce qui change est refait). Loin des
  « 30GB+ » redoutés (étape 4, 9.1) : une seule étape, une cible de LLVM,
  ni documentation ni outils hors `cargo`.
- **Preuves** (`scripts/porte-chaine.sh`) : même spécification que
  `toolchain/x86_64-unknown-silex.attendu.json` ; exemples construits
  sans `RUSTC_BOOTSTRAP` ni `-Zbuild-std`, conformes ; scénarios avec et
  sans KVM ; essais Rust des crates ; essais unitaires de `std` par
  `x.py test` (étape 4, 9.5).
- **Ensuite** : `rustc` pour Silex (11.2, 0.8.0) ; `wild`, `silex-pe` —
  la suite du jalon 5.1.

### 11.2 `rustc` sur Silex (0.8.0)

`scripts/chaine.sh --rustc` construit, avec le `rustc` de l'étape 1 de la
chaîne (11.1), un `rustc` **pour Silex** : `x.py build --stage 2
rustc_codegen_cranelift --host x86_64-unknown-silex`, puis une
édition de liens de plus.

- **Statique, Cranelift seul** : Silex n'a pas de bibliothèque
  dynamique. `rustc_driver` et `rustc_codegen_cranelift` sont construits
  en `rlib` (le relais `rustc` de `bootstrap` retire `dylib` pour Silex) ;
  `codegen-backends = ["cranelift"]` pour la cible : LLVM n'est pas
  construit pour Silex, aucun symbole de LLVM dans l'exécutable (vérifié
  par la porte de la chaîne). Le programme d'entrée
  `toolchain/rustc-silex/main.rs` inscrit Cranelift auprès de
  `rustc_interface` (`STATIC_CODEGEN_BACKEND`, à la place du chargement
  d'une bibliothèque du `sysroot`) puis appelle `rustc_driver::main`.
  Moteur par défaut, aucune option instable à donner.
- **Correctifs** (`toolchain/compilateur/0002`, seize fichiers) :
  `rustc_driver` et Cranelift aussi en `rlib` ; `memmap2` remplacé par la
  lecture en mémoire (`Vec`), comme sous Miri et wasm ; ni `ctrlc` ni
  signaux ; aucun chargement dynamique (`rustc_metadata` : une macro
  procédurale ou un moteur en bibliothèque est refusé avec un message) ;
  `current_dll_path` absent ; racine de la chaîne par défaut `/toolchain`
  (conception, 3), `--sysroot` reste possible ; crates vendues :
  `stacker` (pile allouée, comme Hermit), `getrandom` (`RDRAND`, comme la
  `std`), `target-lexicon` (Silex vu comme `x86_64-unknown-none`, sa
  cible LLVM). Le numéro de version de Cranelift ne prend plus la
  révision du dépôt qui entoure l'arbre (`GIT_CEILING_DIRECTORIES`).
- **Taille et mémoire** : l'exécutable fait 79 Mio sans symboles ; sous
  QEMU, `rustc -vV` et `--print cfg` tournent dans une machine de
  768 Mio, `rustc` limité à 384 Mio (scénario `rustc-silex`).
- **Preuve** (scénario `rustc-silex`, `scripts/scenario-rustc.sh`, avec
  et sans KVM) : `rustc -vV` (hôte `x86_64-unknown-silex`, version de
  Cranelift, aucune de LLVM) ; `rustc --print cfg` (configuration de la
  cible calculée par Cranelift) ; `rustc --crate-type lib /Bienvenue.txt`
  : le fichier est lu par `std::fs` au service d'Ardoise, analysé et
  refusé avec le diagnostic attendu (ligne, colonne, extrait).
- **Pas encore** (0.8.0) : compiler un programme sur Silex — fait en
  0.10.0 (11.3), l'écriture de fichiers étant venue en 0.9.0.

### 11.3 Compiler sous Silex : `/toolchain` (0.10.0)

- **Le choix** : la `std` de la cible et `rustc` lui-même sont dans un
  **volume Ardoise fabriqué sur l'hôte** (`scripts/toolchain-image.sh` :
  `toolchain/bin/rustc`, `toolchain/lib/rustlib/x86_64-unknown-silex/lib`,
  seulement les `rlib` et `rmeta` que nomme le relevé de `x.py` ;
  identifiant et date fixes ; 189 Mio), servi **en lecture seule** par
  `pyrite-toolchaind` (`services/`, un service `no_std` de Pyrite au-dessus
  d'`ardoise-serve` et d'`ardoise-boucle`), et **monté sous `/toolchain`**
  dans l'espace de noms du programme (Basalte 0.13.0, `spawn_in` ;
  `CommandExt::mount`). Plus simple qu'un service de plus dans Ardoise
  (que Pyrite ne modifie pas) et sûr : le volume est lu en place dans les
  pages de l'image de démarrage projetées en lecture seule, le
  périphérique se dit non durable et `ardoise-core` monte alors le
  volume en lecture seule ; le dossier `toolchain` est de plus donné en
  lecture seule. Le scénario vérifie qu'y écrire est refusé.
- **Le volume voyage dans l'exécutable du service** (section
  `.pyrite_volume`, que le chargeur ne charge pas, ajoutée par `objcopy`) :
  l'image de démarrage de Basalte n'accepte que des exécutables (demande
  amont A25).
- **`rustc` est lu au volume** (`Command::new("/toolchain/bin/rustc")`) :
  une capacité `boot-image` ne se transmet pas (`+give` n'est permis
  qu'à `log` et `endpoint:`), un programme lancé par un autre ne voit
  donc pas l'image de démarrage. Lire 79 Mio puis 110 Mio de `rmeta` par
  messages de 256 octets coûte l'essentiel des 33 à 37 s (avec KVM ; 169 à 185 s
  sans) : des images partagées en lecture seule (A1) l'éviteraient.
- **Preuve** (scénario `rustc-silex`, suite) : `exemples/compilation`,
  lancé avec `/toolchain` monté, trouve `libstd-*.rlib`, se voit refuser
  l'écriture sous `/toolchain`, écrit `/bonjour.rs` sur le volume
  d'Ardoise, lance `rustc --edition 2024 --emit obj -o /bonjour.o
  /bonjour.rs` par `std::process::Command` (quota de 640 Mio, machine de
  1,5 Gio) et vérifie l'objet : ELF relocatable x86-64 qui définit
  `main`. Avec et sans KVM. Rouge vu d'abord : le `rustc` de 0.9.0, dont
  la `std` ignorait l'espace de noms, ne trouvait pas `std`
  (`E0463`).
- **Ensuite** (11.4) : l'éditeur de liens sur Silex, l'exécutable, le
  lancer.

### 11.4 Lier et lancer sous Silex : `wild` (0.11.0)

- **Le choix : `wild`**, comme prévu (section 3), par sa bibliothèque
  `libwild` 0.10.0 (crates.io, MIT OR Apache-2.0) **sans réécriture** :
  `toolchain/wild` n'apporte que le programme d'entrée et un système de
  fichiers fait de `std::fs` (trait `libwild::FileSystem`, prévu par
  `wild` pour wasm) : chaque entrée est lue en entier (Silex ne projette
  pas un fichier, `mmap`), la sortie est remplie en mémoire et écrite
  d'un coup à la fin. Plus petit chemin sûr : écrire un éditeur de liens
  pour la seule forme de `x86_64-unknown-silex` (`static-pie`) aurait
  été plus de code à prouver ; `wild` lit déjà les options que `rustc`
  passe à `ld.lld` (`-flavor gnu` compris).
- **Deux correctifs, hors du compilateur** :
  - `libwild` ne connaissait pas `-z separate-loadable-segments` (que la
    cible passe) : il le signalait et posait les segments au décalage
    près ; le chargeur de Basalte refuse alors l'exécutable (« segment
    address not page aligned », vu à `xtask image`). Correctif
    `toolchain/crates/libwild-0.10.0-silex.patch` (`essais/crates-corrigees.txt`) :
    chaque segment chargé commence à une page, dans le fichier comme en
    mémoire. `getrandom` 0.4 prend la copie corrigée déjà utilisée par
    les essais.
  - `rustc` lance l'éditeur de liens par `std::process::Command`, sans
    `CommandExt::quota` : 16 Mio, trop peu pour `wild` (vu : `out of
    memory` à la lecture de `libcompiler_builtins`). Correctif de
    `library/` 0019 : sans `quota`, la `std` prend la variable
    d'environnement `SILEX_CHILD_QUOTA` (octets) du parent, sinon
    16 Mio ; le programme qui lance `rustc` la lui donne.
- **`/toolchain/bin/wild`** est construit pour Silex par la voie légère
  (`scripts/std.sh toolchain/wild`) et mis au volume de la chaîne ;
  `rustc -C linker=/toolchain/bin/wild` le lance, avec l'espace de noms
  qu'il a reçu.
- **Preuve** (scénario `rustc-silex`, fin) : `exemples/compilation`
  lance `rustc --edition 2024 -C linker=/toolchain/bin/wild -o /bonjour
  /bonjour.rs` (quota de 640 Mio, `wild` 128 Mio), vérifie l'exécutable
  (ELF indépendant de la position, x86-64), le lance par
  `std::process::Command::new("/bonjour")` (lu sur le volume d'Ardoise)
  et lit `bonjour` sur sa sortie : compiler et lier prend 38 à 39 s avec KVM,
  194 s sans (dont la lecture de `rustc` et des `rmeta`, 11.3). Rouge vu d'abord : `wild`
  manquait de mémoire avant 0019. Sur l'hôte, un `bonjour` pour Silex lié
  par le même `wild` démarre sous QEMU.

### 11.5 Macros procédurales sous Silex (0.12.0)

- **Le choix : un processus à part**, pas le chargement dynamique.
  Silex n'a ni chargeur de bibliothèques ni `dlopen` ; en écrire un
  (relocations, symboles, TLS d'un module chargé tard) dans `rt` serait
  du code de plus, privilégié, dans chaque processus. Le pont de
  `proc_macro` est déjà fait pour la séparation : `rustc` et la macro
  n'échangent que des tampons d'octets (poignées numérotées, symboles en
  chaînes) par une fonction `dispatch`. Il suffit de faire passer ces
  tampons par des tuyaux. Sûr de surcroît : la macro ne partage plus la
  mémoire de `rustc`, une macro qui meurt ou qui ment ne le fait pas
  paniquer, et elle tournera un jour sans capacité (plan 5.3, tâche 3).
- **Côté macro** : sur un `rustc` qui tourne sur Silex et pour Silex, une
  crate `proc-macro` est **liée en exécutable** (`static-pie`, par `wild`)
  ; le harnais des macros (`rustc_builtin_macros`) y ajoute un point
  d'entrée `#[rustc_main] fn main() { proc_macro::bridge::remote::serve(_DECLS) }`.
  `--list` écrit la liste des macros (genre, nom, attributs d'aide) ;
  `--expand <n>` déroule la macro `n`, son pont sur l'entrée et la sortie
  standard. Le fichier garde le nom d'une bibliothèque
  (`lib<nom>.so`) et ses métadonnées (section `.rustc`), que `rustc`
  lit comme celles d'une bibliothèque dynamique.
- **Côté `rustc`** : `rustc_metadata` lance `<macro> --list` au lieu de
  `dlopen` et fait de chaque entrée une macro dont le client est
  `Remote` ; `Client::run` passe alors par une stratégie d'exécution qui
  lance `<macro> --expand <n>` et sert ses requêtes. Trames : étiquette,
  longueur (u64), charge ; 1 Gio au plus ; une trame tronquée, trop longue,
  inattendue, ou un enfant mort deviennent une panique de la macro,
  rapportée par `rustc`.
- **Correctifs** : `toolchain/compilateur/0003-macros-procedurales-silex.patch`
  (`rustc_session` : `proc_macro_as_executable`, sortie permise ;
  `rustc_codegen_ssa` : édition des liens en exécutable ; `rustc_passes`
  : point d'entrée cherché ; harnais ; `rustc_metadata` ; la section
  `.rustc` des métadonnées marquée `SHF_GNU_RETAIN`, que `wild`, qui
  nettoie par défaut les sections non référencées, jetait sinon ; et
  Cranelift construit avec sa fonctionnalité `unwinding`, sans laquelle
  `catch_unwind` ne rattrape rien dans le code compilé sous Silex : une
  macro qui panique finissait avec 101 au lieu de rendre sa panique) et
  `toolchain/patches/0020-silex-macros-procedurales.patch`
  (`proc_macro::bridge::remote`, le champ `remote` de `Client`). Rien ne
  change pour la chaîne de l'hôte : elle construit le compilateur pour
  Silex avec des macros pour Linux (premier essai : le compilateur pour
  Silex ne se liait plus, ses macros étant devenues des exécutables de
  Silex ; la règle ne vaut donc que pour un `rustc` qui tourne sur
  Silex).
- **Preuve** (scénario `rustc-silex`, fin) : sous Silex, `rustc
  --crate-type proc-macro` (édition 2021) fait d'une dérivation maison
  (`#[proc_macro_derive(Bonjour, attributes(salut))]`) l'exécutable
  `/libbonjour_derive.so` ; `rustc --extern
  bonjour_derive=/libbonjour_derive.so` (édition 2024) compile une crate
  qui la dérive ; le programme écrit `bonjour de Silex, champ salut`.
  Une macro de la même crate qui panique : `rustc` rapporte `proc macro
  panicked` avec le message de la macro, et finit avec 1. La sortie
  d'erreur d'une macro est recopiée sur celle de `rustc` et citée
  quand la macro échoue.
  Avec et sans KVM : chaque `rustc` prend 36 à 38 s avec KVM, 218 à
  234 s sans (la lecture de la chaîne d'abord, 11.3). Rouge vu d'abord : `dropping unsupported
  crate type proc-macro`.
- **Depuis 0.13.0** : la macro sans rien de `rustc`, l'échéance, le
  canal séparé et l'assembleur (11.6).

### 11.6 Macro sans capacité ; `asm!` et `global_asm!` sous Silex (0.13.0)

- **La macro sans rien de `rustc`** : `rustc` lance l'exécutable d'une
  macro (`--list` comme `--expand`) avec
  `std::os::silex::process::CommandExt::sandbox` (correctif de
  `library/` 0021) : l'enfant ne reçoit ni le journal, ni le service de
  fichiers, ni l'espace de noms de son parent ; seulement ses trois
  tuyaux, son environnement et son quota (celui des enfants de `rustc`,
  `SILEX_CHILD_QUOTA`). Sans service de fichiers, tout chemin rend
  `Unsupported`, qu'il existe ailleurs ou non : la macro ne distingue
  pas la source que `rustc` compile d'un fichier absent. Le plan 5.3
  demandait `NotFound` ; `Unsupported` est ce que `std` rend déjà à un
  processus sans service (exemple `hello`), et le dire autrement serait
  mentir sur la cause. Rien de plus n'est accordé : le protocole n'exige
  aucun fichier, `rustc` lit lui-même les sources et passe les jetons.
- **L'échéance** : `SILEX_PROC_MACRO_DEADLINE` secondes dans
  l'environnement de `rustc` (600 par défaut), depuis le lancement de la
  macro. Un fil de garde attend la fin de la conversation au plus ce
  temps (`recv_timeout`, `futex_wait` avec échéance), puis tue l'enfant
  (`Child::kill`) : ses tuyaux se ferment, la conversation s'arrête, et
  `rustc` rapporte `proc macro … did not finish within N s: killed`
  comme une panique de la macro. Une macro qui répond hors protocole est
  aussi tuée.
- **Le canal du protocole** : l'entrée et la sortie standard de l'enfant
  portent le pont ; dans la macro, `std::os::silex::io::take_stdio` les
  prend pour lui seul avant que la macro ne tourne, et `print!` ou
  `io::stdout()` écrivent dès lors sur la sortie d'erreur ; l'entrée
  standard est vide. Plutôt qu'un quatrième tuyau, qui aurait demandé
  un nom de capacité de plus et un cas à part dans le lancement : les
  tuyaux existent, il suffit que rien d'autre ne s'en serve.
- **Le protocole éprouvé** : `converse` (côté `rustc`) et le lecteur de
  la liste sont séparés du lancement et essayés par `x.py test
  library/proc_macro` pour Silex (`chaine.sh --essais`) : trames
  tronquées (en-tête, charge, après une requête), trop longues (refusées
  avant toute lecture de la charge), inattendues (`R`, `I`, `L`, 0,
  0xff), liste tronquée à chaque octet, octets de trop, genre inconnu,
  nom pas en UTF-8, compte démesuré sans données. Chaque cas rend une
  erreur, que `rustc` rapporte comme une panique de la macro.
- **L'assembleur : `silex-as`, écrit ici** (`toolchain/silex-as`) :
  analyse de la syntaxe Intel de GNU as (celle que cg_clif écrit pour
  `asm!` et `global_asm!`), encodage par **`iced-x86`** 1.22 (MIT),
  objet ELF par **`object`** 0.37 (MIT OR Apache-2.0) ; aucun C. Écarté :
  Keystone (C++, sur LLVM), LLVM lui-même (cg_clif relance par défaut
  `rustc` avec `-Zcodegen-backend=llvm` pour assembler ; le `rustc` de
  Silex n'a pas LLVM et n'en aura pas) ; `iced-x86` n'encode qu'une
  instruction à la fois et aucune crate Rust trouvée n'assemble le texte
  de GNU as (macros, sections, relocations). Le
  correctif du compilateur 0004 fait lancer à cg_clif, sous Silex,
  `<racine>/bin/silex-as -o <objet>` (`/toolchain/bin/silex-as`), le
  texte sur l'entrée ; il active aussi les opérandes `sym`
  (`inline_asm_sym`).
- **Ce que `silex-as` assemble** : instructions x86-64 qu'`iced-x86`
  encode, choisies comme GNU as (forme la plus courte, ordre inverse de
  `xchg` et `test`, registres de segment, immédiat signé puis non
  signé) ; sauts courts allongés au besoin (relaxation exacte) ;
  directives de section, de symbole, de données, d'alignement (bourrage
  de nops identique), `.set`, macros (`.macro`, `.irp`, `.rept`, `.if`) ;
  relocations `R_X86_64_64`, `32`, `32S`, `PC32`, `PLT32`, `TPOFF32` et
  les petites. Le reste est refusé par un message avec le numéro de
  ligne : syntaxe AT&T, `.code16` et `.org` (le trampoline de démarrage
  des cœurs, `smp.rs`, est le seul cas du noyau), `.cfi_*`, groupes de
  sections, `@GOTPCREL`.
- **Preuve sur l'hôte** : le corpus tiré de Basalte (tout
  `global_asm!` et `asm!` du noyau hors `smp.rs`, entrée, `usercopy`,
  bibliothèque de l'espace utilisateur) et des cas écrits à la main sont
  assemblés par `silex-as` et par GNU as 2.47 : sections, symboles et
  relocations identiques (essais `gnu_as`), sortie déterministe.
- **Preuve sous Silex** (scénario `rustc-silex`) : la crate qui dérive
  la macro maison l'emploie aussi pour lire `/derive.rs`, un chemin
  absent et `/toolchain/bin/rustc` (`Unsupported` les trois fois), et
  pour écrire 300 lignes sur sa sortie standard puis lire son entrée
  (`0 octets lus`, le pont intact) ; une crate dont une macro panique et
  une autre boucle, avec une échéance de 30 s : `rustc` rapporte la
  panique et `did not finish within 30 s: killed`, finit avec 1, en 64 s
  avec KVM et 196 s sans ; une crate avec `asm!` (`inout`, étiquettes
  numérotées, `lock xadd`, `bswap`) et `global_asm!` (sections,
  `.p2align`, données, opérandes `const` et `sym`), compilée sous Silex
  en 39 s avec KVM et 194 s sans (comme une crate sans assembleur), écrit
  `asm: 16 10 14 21 42 0x78563412`. Les sept essais du protocole passent
  sous Silex.

### 11.7 `sbuild` sur l'hôte (0.14.0)

- **Ce qu'il lit** : le **plan**, sortie de `cargo metadata
  --format-version 1 --locked --all-features --filter-platform <cible>`
  faite sur l'hôte (`sbuild plan`), pour le graphe des paquets et leurs
  versions (le verrou appliqué) ; les `Cargo.toml` pour ce que le plan ne
  dit pas (lints, profils de la racine) ; `.cargo/config.toml` pour les
  `rustflags` de la cible. Les chemins du plan sont rapportés à la
  racine donnée (sous Silex : `/src`).
- **Les fonctionnalités, résolues par `sbuild`** : la résolution de
  `cargo metadata` unifie celles des dépendances de développement
  (`basalte-slab` y a `sim`, venue des dev-dependencies de `basalte-cap`,
  que `cargo build` ne passe pas). `sbuild` résout comme le résolveur 2 :
  dépendances normales seules, `dep:x`, `x/f`, `x?/f`, fonctionnalités
  implicites des dépendances optionnelles ; `--all-features` sert
  seulement à ce que le plan contienne toutes les dépendances possibles.
- **Les commandes** : celles de `cargo build -v`, argument pour argument
  (profil, lints triés comme cargo — priorité puis nom décroissant —,
  `--cfg feature`, `--check-cfg`, `-C incremental` des membres,
  `-L dependency`, `--extern` vers les `.rmeta`, `rustflags` en dernier),
  aux empreintes de nommage près (`-C metadata`, `-C extra-filename` :
  un SHA-256 tronqué du paquet, de la cible, du profil, des
  fonctionnalités et des dépendances ; SHA-256 d'Onyx, seule couche
  cryptographique de Silex, depuis 0.14.1) et sans `--error-format=json`.
  `sbuild build --dry-run` les écrit.
- **Reconstruire selon le contenu** : l'empreinte d'une unité est faite
  de la version de `rustc`, de ses arguments, du contenu de chaque source
  de son fichier `.d` et des empreintes de ses dépendances ; gardée à
  côté des sorties, écrite après un `rustc` réussi, effacée avant d'en
  lancer un. Une date changée sans changement de contenu ne refait rien.
- **Refusé, pour l'instant** : `build.rs`, macros procédurales, paquets
  hors de l'espace de travail (`vendor/`), `lto`, profils hérités ; `-j`
  (une unité après l'autre) et le verrou de `/target` viennent avec
  `build.rs` (0.16.0).
- **Preuve sur l'hôte** (`sbuild-vs-cargo`, essais de
  `toolchain/sbuild`) : les 24 bibliothèques `no_std` de Basalte
  (`lib/`), profils `dev` et `release`, et un espace d'essai (défauts,
  optionnelles, faibles, renommage, dépendance de développement non
  unifiée, nom de bibliothèque à part, lints, profils, `rustflags`) :
  mêmes commandes que `cargo build -v` ; construction réelle de l'espace
  d'essai, rien à refaire la seconde fois ni après une réécriture à
  l'identique, la chaîne des dépendants après un changement.
- **L'assembleur 16 bits** n'est pas requis : les bibliothèques visées
  (`frame-alloc`, `cap` et leurs dépendances) n'ont pas d'assembleur ;
  seul `kernel/src/smp.rs` emploie `.code16` et `.org`, au jalon 5.6.

### 11.8 Un crate du noyau construit sous Silex (0.15.0)

- **`core` et `alloc` de `x86_64-unknown-none`** : `x.py build --stage 1
  library` construit aussi la cible du noyau (`core`, `alloc`,
  `compiler_builtins`) ; `scripts/toolchain-image.sh` les range sous
  `/toolchain/lib/rustlib/x86_64-unknown-none/lib` d'après le relevé de
  `x.py`.
- **`sbuild` sous Silex** : `/toolchain/bin/sbuild`, lancé par
  `exemples/noyau` dans une copie de l'espace de travail de Basalte
  (`/toolchain/essais/basalte` : `Cargo.toml`, verrou, `.cargo`, `lib/`,
  et le plan fait sur l'hôte). Il construit `basalte-frame-alloc` et
  `basalte-cap` avec leurs dépendances (douze bibliothèques) par
  `/toolchain/bin/rustc`, chacun sous son quota, et ne refait rien la
  seconde fois. `RUSTFLAGS` et `CARGO_ENCODED_RUSTFLAGS` remplacent les
  `rustflags` de `.cargo/config.toml`, comme pour cargo.
- **Mêmes octets que l'hôte** : la référence est faite sur l'hôte par
  `sbuild` avec un `rustc` de l'hôte qui a le même moteur que celui de
  Silex. Le `rustc` de l'étape 1 ne convient pas : lié statiquement, il
  ne peut pas charger le moteur Cranelift en bibliothèque dynamique
  (seconde copie de `librustc_driver`, « cannot allocate memory in static
  TLS block »). `toolchain/rustc-hote/main.rs` (trente lignes) lie la
  `rlib` de Cranelift de l'étape 1 au pilote de l'étape 1 et la donne à
  `rustc_interface` (`Config::make_codegen_backend`), comme le programme
  d'entrée du `rustc` de Silex (11.2) ; `scripts/chaine.sh --rustc` le
  construit (`target/chaine/rustc-hote`). Il règle les options de session
  comme `rustc_driver::main`, que le `rustc` de Silex appelle :
  `trimmed_def_paths`, suivie par le hachage de la crate (sans elle, même
  une crate vide `no_core` diffère). Les deux côtés passent
  `-Zcodegen-backend=cranelift` (suivi aussi) et
  `--remap-path-prefix=<racine>=/basalte`. Sa racine n'a que les
  bibliothèques de `x86_64-unknown-none`, comme `/toolchain` : sans
  `lib/rustlib/src`, `rustc` laisse `/rustc/<révision>` aux chemins de
  `core` (messages de panique du code de `core` copié dans la crate) au
  lieu de les rendre aux sources de l'hôte. Sur l'hôte, deux racines et
  deux dossiers de construction différents donnent les mêmes octets.
- **Le numéro de Cranelift** (`.comment` des objets : « with cranelift
  0.130.0 ») prenait la révision du dépôt git qui entoure l'arbre de la
  chaîne, celui de Pyrite, pour l'hôte seulement : `scripts/chaine.sh`
  cache désormais git à toute la construction (`GIT_CEILING_DIRECTORIES`)
  et refait une construction qui porte une révision.
- **Images projetées de Basalte (v0.17.0)** : pas encore employées. Lancer
  `rustc` sans copie demande que `std::process::Command` et
  `pyrite-toolchaind` passent par `Loader::spawn_from` ; ce sera une
  version suivante.

### 11.9 Scripts de construction, `-j` et `vendor/` (0.16.0)

- **Deux contextes** : la résolution des fonctionnalités (résolveur 2)
  sépare la cible et l'hôte. Un script de construction et ses
  dépendances de construction sont résolus pour l'hôte, à part : un
  paquet employé des deux côtés a ses fonctionnalités de chaque côté
  (`scripts-outil` a `hote` pour le script de `scripts-gen`, pas pour la
  cible), comme cargo.
- **Unités** : pour un paquet qui a un `build.rs`, la compilation du
  script (exécutable de l'hôte, `build/<paquet>-<empreinte>`), son
  lancement (`OUT_DIR` sous `<cible>/<profil>/build/…/out`), puis la
  bibliothèque. Les unités de l'hôte suivent le profil `build-override`
  par défaut de cargo (`opt-level` 0, déroulement, `codegen-units` non
  réglé) et ne reçoivent pas les `rustflags` de la cible. Ce que le
  script écrit (`cargo::` ou `cargo:`) règle la bibliothèque dans l'ordre
  de cargo : `-L`, `-l`, `--cfg`, `--check-cfg` après les `rustflags`,
  `rustc-env` à son environnement, `metadata` aux `DEP_<links>_<clé>` des
  scripts dépendants ; une instruction inconnue (`rustc-flags`…) est
  refusée par un message. Le script reçoit l'environnement de cargo :
  `OUT_DIR`, `TARGET`, `HOST`, `PROFILE`, `OPT_LEVEL`, `DEBUG`,
  `NUM_JOBS`, `RUSTC`, `CARGO_FEATURE_*`, `CARGO_CFG_*` (d'après `rustc
  --print cfg`, gardé dans le dossier de construction : sous Silex,
  chaque lancement de `rustc` coûte sa lecture), `CARGO_PKG_*`,
  `CARGO_MANIFEST_DIR`, `CARGO_MANIFEST_LINKS`,
  `CARGO_ENCODED_RUSTFLAGS`. `rustc` reçoit aussi les `CARGO_PKG_*`,
  `CARGO_CRATE_NAME`, `CARGO_MANIFEST_DIR`, `CARGO_PRIMARY_PACKAGE`.
- **Relance** : un script est relancé si son exécutable, son
  environnement (hors `NUM_JOBS`) ou le contenu de ce que sa dernière
  sortie nomme par `rerun-if-changed` change (sans cela : tout le dossier
  du paquet, `target` exclu), ou la valeur d'une variable de
  `rerun-if-env-changed`.
- **Bac à sable sous Silex** : le script est lancé par
  `CommandExt::sandbox` (il ne reçoit rien de `sbuild` : ni journal, ni
  fichiers, ni espace de noms) avec deux montages seulement : l'espace de
  travail, par une poignée dérivée en lecture seule, et son `OUT_DIR`,
  par une poignée dérivée en écriture, chacune bornée à son dossier par
  le service de fichiers (`Request::Derive` d'Ardoise), avec le seul
  droit `SEND` (il ne peut pas les donner plus loin), sous son quota.
  `std::os::silex::fs::derive` (correctif 0022, `KernelLink::call_taking`
  dans `silex-rt-std`) fait la poignée ; à sa fin, elle est rendue au
  service, qui la révoque avec ses copies. Le scénario `sbuild-build` le
  vérifie de l'intérieur : le script de `scripts-app` ne voit pas
  `/toolchain`, lit ses sources, ne peut pas y écrire, écrit dans son
  `OUT_DIR`. Sur l'hôte, rien ne change (comme cargo).
- **`-j` et mémoire** : jusqu'à `-j` unités à la fois, chacune dès que
  ses dépendances sont faites. `--memory` (ou `SBUILD_MEMORY`) est la
  mémoire de `sbuild`, `--job-memory` (ou `SILEX_CHILD_QUOTA`) celle de
  chaque `rustc` ou script, `--reserve` (64 Mio) ce que `sbuild` garde :
  `-j` est ramené à ce qui tient, et la construction refusée par
  `quota.memory` avant tout lancement si rien ne tient. Sous Silex,
  chaque enfant reçoit ce quota, et `rustc` en passe le quart
  (`--link-memory`) à l'éditeur de liens, à l'assembleur et aux macros.
- **Verrou** : un seul `sbuild` par dossier de construction,
  `<target-dir>/.sbuild-lock` créé exclusivement (pas de `File::lock`
  sous Silex), retiré à la fin ; laissé par un `sbuild` tué, le message
  dit de le retirer.
- **`vendor/`** : un paquet copié par `cargo vendor` sous la racine est
  construit comme cargo le construit (chemin entier de ses sources,
  `--cap-lints allow`, sans les lints de l'espace) ; un paquet d'un
  registre hors de la racine est refusé.
- **Éditeur de liens** : `CARGO_TARGET_<TRIPLE>_LINKER` ou
  `target.<triple>.linker`, pour la cible et pour l'hôte (`-C linker`,
  place de cargo) : sous Silex, `/toolchain/bin/wild` pour les scripts.
- **`sbuild-vs-cargo`** étendu : `tests/scripts` (trois crates, deux
  scripts, `cfg-if` 1.0.0 copié par `cargo vendor`) est construit pour de
  bon par cargo puis par `sbuild -v`, en `dev` et en `release` : mêmes
  sept commandes `rustc`, ce que les scripts ajoutent compris, et même
  `OUT_DIR`.
- **Mêmes octets que l'hôte** : les quatre `.rlib` de la cible faites sous
  Silex sont identiques à celles du `rustc` de l'hôte avec Cranelift, les
  sources et le dossier de construction renommés des deux côtés
  (`include!` du code généré inscrit son chemin). La racine de
  `rustc-hote` a désormais aussi la `std` de l'hôte de l'étape 1 et son
  éditeur de liens (`gcc-ld`, `rust-lld`), pour lier les scripts sur
  l'hôte.

### 11.10 Plan natif et `sbuild test` (0.17.0)

- **Plan natif** (`src/native.rs`) : `sbuild` lit le `Cargo.toml` de la
  racine, ses membres, leurs dépendances de chemin et `Cargo.lock`, et
  écrit un plan de la forme de `cargo metadata` (paquets, cibles
  `lib` et `custom-build`, dépendances avec leur sorte, leur plateforme
  et leur nom d'`extern`, résolution). Les champs hérités
  (`version.workspace = true`…) et les dépendances `workspace = true`
  (fonctionnalités ajoutées, `optional` du membre) suivent cargo. Une
  dépendance de registre est cherchée dans `vendor/` (remplacement de
  source de `.cargo/config.toml`) puis dans le cache de `$CARGO_HOME` ;
  absente (sous Silex), le paquet reste dans le plan sans source, et
  seule une construction qui en a besoin est refusée (« outside the
  workspace »). Une dépendance optionnelle n'est résolue que si
  `Cargo.lock` la porte pour ce paquet. Les dépendances de développement
  ne sont suivies que pour les membres. Les conditions `cfg(...)` sont
  évaluées par `src/cfg.rs` d'après `rustc --print cfg`.
- **Preuve sur l'hôte** : le plan natif, normalisé, égale celui de
  `cargo metadata` sur l'espace d'essai, l'espace des scripts, Basalte
  entier et vingt espaces de travail tirés au hasard (dépendances de
  toutes sortes, renommages, optionnelles, plateformes, `build.rs`,
  `links`, `cfg-if` vendu un tirage sur deux) : 264 entrées identiques.
- **Empreintes** : un paquet de chemin est nommé par
  `path+file://.` suivi de son chemin relatif : l'empreinte de nommage ne
  dépend plus de la racine où le plan a été fait. Mêmes noms de
  fichiers avec le plan natif ou celui de cargo.
- **`sbuild test`** : les paquets demandés comptent leurs dépendances de
  développement (résolution comprise : `essai-b` reçoit `dev` par la
  dépendance de développement d'`essai-a`). Une unité d'essais par paquet,
  après les autres : même source que la bibliothèque, `--test`, sans
  `--crate-type`, `--emit=dep-info,link`, `--extern` vers les `.rlib` des
  dépendances normales et de développement. `panic` est déroulé pour
  toute la construction, comme cargo. Les exécutables sont lancés l'un
  après l'autre depuis le dossier de leur paquet, sortie vers celle de
  `sbuild`, avec les quotas de mémoire des unités ; un échec est rapporté
  par paquet. Commandes `rustc` identiques à `cargo test --no-run -v`
  (essai `essais_comme_cargo`).
- **Q8** : le déroulement de Cranelift fonctionne. Les 247 essais de
  `basalte-cap` (dont un `#[should_panic]`) et les 32 de
  `basalte-frame-alloc` passent construits par le `rustc` de l'hôte avec
  Cranelift ; sous Silex, scénario `kernel-tests-on-silex`.
- **Mémoire de `sbuild` comptée** : sous Silex, le quota d'un enfant est
  pris sur celui du parent ; `sbuild` à 2400 Mio avec deux unités de
  1100 Mio échouait (« no quota left for the child ») parce que sa réserve
  fixe (64 Mio) ne couvrait pas son tas (plan de 35 paquets, graphe).
  L'exécutable `sbuild` compte désormais son tas (allocateur global
  `sbuild::memory::Counting`), et l'ordonnanceur, avant chaque lancement,
  ne garde que les unités qui tiennent dans `budget − (réserve + 2 × tas)`
  et écrit « Jobs reduced to N » quand il en lance moins que `-j`. Un
  lancement refusé (`QuotaExceeded`) pendant que d'autres tournent remet
  l'unité à plus tard et baisse le nombre d'unités à la fois ; refusé
  sans autre unité en cours, c'est un échec. Le noyau sait lire le compte
  d'un processus (`process_status`, `PROCESS_STATUS_ACCOUNT`), mais `std`
  ne l'offre pas encore : le compte du tas suffit à `sbuild`.
- **Assembleur et quota de `rustc`** : Cranelift compile les unités de
  code d'une crate en parallèle (le jobserver par défaut de `rustc` a 32
  jetons), et chaque unité qui a de l'assembleur lance `silex-as`. Au
  quota par défaut des enfants de `rustc` (`SILEX_CHILD_QUOTA`, prévu pour
  l'éditeur de liens), plusieurs assembleurs à la fois épuisaient le
  quota de `rustc`. Le correctif 0004 les sérialise (verrou global) et
  donne à chacun 64 Mio.
- **Volume de travail** : construits en release, les essais du noyau
  occupent 13 Mio, plus que le volume en mémoire d'`ardoised` (8 Mio,
  fixé par Ardoise). `pyrite-workd`, second exécutable du paquet
  `pyrite-toolchaind`, sert un volume Ardoise en mémoire de 64 Mio qui
  n'accorde que `work`, en écriture ; le lanceur monte son troisième
  point d'accès sous `/work`. `silex-run.sh` l'ajoute avec
  `PYRITE_WORK=1` (service `work`, 112 Mio, capacités `receive+tag` et
  `log`). Le volume disparaît avec le système : il ne sert qu'aux
  constructions, pas à garder des fichiers.

### 11.11 Le noyau entier lié par `wild` (0.18.0)

- **Décision** : `wild` lie le noyau tel qu'il est, avec son `linker.ld`
  (PHDRS, `--orphan-handling=error`) ; ni éditeur de liens maison, ni
  changement demandé à Basalte. `libwild` 0.10.0 savait lire PHDRS mais
  plaçait mal : on étend le correctif de Pyrite
  (`toolchain/crates/libwild-0.10.0-silex.patch`, code et commentaires
  à la manière de l'amont, rien proposé en amont).
- **Disposition avec PHDRS, comme GNU ld** :
  - un segment commence au compteur d'adresses ; seul le décalage dans
    le fichier est ajusté (congruence avec l'adresse) ;
  - les en-têtes du fichier et des programmes, hors de tout segment, ne
    prennent pas de place en mémoire ;
  - les affectations de `.` qui précèdent une section passent avant le
    début du segment qu'elle ouvre (`. = ALIGN(4096)` venait après :
    « Cannot move location counter backwards ») ;
  - une section non chargée (`.symtab 0 : { … }`) n'hérite pas des
    segments de la section d'avant (« Missing memory offset ») ;
  - pas de `.relro_padding` : le script dispose lui-même ses segments ;
  - la fin d'une section qui contient un `. = ALIGN()` interne est la
    fin de son dernier morceau (`__rodata_start` était faux).
- **Sections que l'éditeur fabrique** : `*(.got)` place la table
  d'adresses globales dans la section du script (`.data` du noyau),
  comme GNU ld et lld ; les tables que l'éditeur écrit lui-même
  (`.symtab`, `.strtab`, `.shstrtab`, relocations, groupes) ne sont
  jamais recopiées des entrées, même nommées par le script ;
  `--strip-debug` retire aussi les `.debug_*` que le script place ;
  `/DISCARD/ : { *(.comment) }` retire aussi l'identité de l'éditeur.
- **`R_X86_64_PLT32` hors du texte** : vers un symbole non
  interposable, le saut va droit au symbole même dans une section non
  exécutable (la sonde de `usertest.rs`, du code recopié avant de
  s'exécuter, faisait une PLT).
- **Enveloppe `wild`** : une section vide n'est pas orpheline ; une
  orpheline est dite avec sa taille.
- **Preuve sur l'hôte** : `toolchain/wild/tests/phdrs.rs` lie un objet à
  la manière du noyau (`tests/noyau/noyau.o`) par deux scripts, dont
  celui du noyau : mêmes segments que GNU ld 2.47, aux 24 octets près de
  la `.got.plt` réservée que GNU ld ajoute aux données ; sans le
  correctif, « Cannot move location counter backwards ». Le vrai noyau,
  lié par `wild` sur l'hôte : même point d'entrée, mêmes trois segments
  (R-X, R--, RW-) aux mêmes adresses que GNU ld ; il démarre sous QEMU
  (`silex-run.sh`, `PYRITE_NOYAU`) avec la même sortie que le noyau de
  `xtask` (rust-lld, qui fusionne davantage de chaînes : données une page
  plus bas).
- **`kernel-on-silex`** (`exemples/noyau-entier`,
  `scripts/scenario-noyau-entier.sh`) : sous Silex, `sbuild build
  --release -p basalte-kernel` sans plan de l'hôte, `rustc` avec
  Cranelift (`global_asm!` par `silex-as`, trampoline 16 bits compris),
  `wild` qui lit `linker.ld` ; le noyau est recopié au journal (base64,
  lignes numérotées, le lanceur cadence), reconstitué et contrôlé sur
  l'hôte, puis démarré à la place de celui de `xtask`.

- **Deux correctifs de cg_clif pour le noyau** :
  - 0005 (`toolchain/compilateur/0005-deroulement-selon-panic.patch`) :
    le correctif 0003 (déroulement) faisait nommer
    `rust_eh_personality` par chaque objet, même avec `panic = abort` ;
    le noyau, sans personnalité, ne se liait pas. Les tables de
    déroulement restent (`.eh_frame`), mais la personnalité et les LSDA
    ne sont émises que si la session déroule (`panic = unwind`).
  - 0006 (`toolchain/compilateur/0006-asm-global-sym-visible.patch`) :
    cg_clif assemble le `global_asm!` d'une unité de code dans un objet à
    part (`….asm.o`) ; une fonction interne nommée par un opérande `sym`
    (`basalte_kernel::smp::secondary`) y était introuvable. Elle devient
    globale cachée (`Hidden`) : visible de l'objet de l'assembleur, pas
    hors de la crate.
- **Pile de démarrage du noyau** : construit par Cranelift, le noyau
  débordait sa pile de démarrage (16 pages, 64 Kio) dans
  `basalte_cap::Kernel::new` : Cranelift donne à cette fonction un cadre
  de 32 Kio (LLVM 8,6 Kio), et 47 Kio à `objects::init` qui l'appelle
  (LLVM 18,9 Kio). Ce n'est pas un défaut des correctifs : Cranelift ne
  partage pas les emplacements de pile entre valeurs et recopie les
  grosses valeurs rendues. Décision : Basalte construit `Kernel` en place
  et donne à sa pile de démarrage une marge et une page de garde
  (Basalte 0.17.2, d567399) ; la réduction des cadres de Cranelift reste à la
  feuille de route (13, R9).
- **Mesures** : sous Silex, `basalte-kernel` (25 unités) construit en
  1614 s avec KVM (machine libre), 10 581 s sans KVM ; noyau de
  1 417 660 octets recopié en 481 à 511 s ; le même noyau avec et sans
  KVM, qui démarre dans les deux cas (Basalte 0.17.2).

### 11.12 Le noyau reproductible ; `check-codegen` ; LLVM contre Cranelift (0.19.0)

Jalon 5.7 ramené au noyau : le chargeur PE et l'arborescence entière
attendent les tâches 2 à 4 de 5.6 (`xtask` sous Silex).

- **`check-codegen`** (`toolchain/controle`, outil de l'hôte en Rust,
  `iced-x86`) : le contrôle permanent décidé en 7.4, écrit enfin. Refusé
  dans les sections exécutables d'un noyau : toute **écriture** d'un
  registre MMX, SSE, AVX (masques et tuiles compris), x87, ou de
  `MXCSR` ; tout accès mémoire par `rsp` seul avec un déplacement
  négatif. Permis : la **lecture** de ces registres (l'autotest de
  Basalte lit `xmm0` pour prouver que l'état d'un fil n'a pas fui ; une
  lecture ne change pas l'état d'un fil), la sauvegarde et la
  restauration de l'état entier (`fxsave`, `xsave`, `xrstor`…), les
  accès indexés par `rsp` (adresse au-dessus de `rsp`), et les fonctions
  de `toolchain/controle/permis-basalte.txt` (l'`asm!` écrit à la main :
  `features::init`, qui pose par `fninit` et `ldmxcsr` le gabarit d'état
  des fils). Décodage linéaire repris au début de chaque fonction ; les
  tables de sauts que Cranelift met dans le texte, juste après le
  `jmp r` qui s'en sert (`lea r, [rip + d]` qui vise la table), sont
  sautées : `N + 1` entrées quand l'index est borné par
  `mov r, N ; cmp ; cmovb`, sinon jusqu'au plus proche code visé.
  Résultat : 0 refusée sur le noyau de LLVM et sur celui de Cranelift
  (construit sous Silex) ; témoin, un exécutable de l'hôte : 1 890
  refusées. Lancé par la porte ordinaire (noyau de LLVM) et par
  `kernel-on-silex` (noyau de Cranelift).
- **`repro`** : le noyau construit sous Silex est identique à l'octet au
  même noyau construit sur l'hôte par la même chaîne (`rustc-hote`,
  `sbuild`, `wild`, `silex-as`), chemins de l'hôte renommés en ceux de
  Silex (`--remap-path-prefix`). Deux écarts levés : `rustc-hote`
  confiait `global_asm!` à un `rustc` avec LLVM (« nightly » exigé) — le
  correctif 0004 prend `silex-as` dès que la racine de la chaîne le porte
  (`toolchain-image.sh` le copie dans `rustc-hote/bin`) ; et
  `RUSTC_BOOTSTRAP=1` fait de `rustc` un « nightly », qui nomme les
  symboles en v0 (hachages et ordre des chaînes fusionnées changés) —
  retiré, `rustc-hote` prend Cranelift sans option instable.
  `repro-diff` (même outil) dit, sinon, chaque différence : en-tête,
  segments, sections (taille, adresse, premier octet différent et son
  symbole), symboles, relocations.
- **`repro-smp`** : sous Silex à 4 cœurs, `sbuild -j 2` (réduit à une
  unité par la mémoire, et dit), le noyau est le même ; sur l'hôte,
  `-j 6` aussi. Le **démarrage** de ce noyau sur 4 cœurs échoue : double
  faute dans la sonde de pile de `refill_groups` (cadre de 4 104 octets),
  sur le chemin du minuteur (`thread_tick`) ; les piles des autres cœurs
  de Basalte ont quatre pages (16 Kio). Le noyau de LLVM démarre sur 4
  cœurs. En 0.19.0, les démarrages du scénario se faisaient sur un cœur ;
  demandé à Basalte (piles des autres cœurs avec marge et garde, comme
  celle du cœur 0, A27). **Depuis 0.19.1** (Basalte 0.27.0, `6a7ecff`,
  qui porte les piles de 0.25.0 : 256 Kio par cœur), `kernel-on-silex
  --smp 4` démarre le noyau qu'il a construit sur 4 cœurs, et la porte
  de la chaîne le lance avec KVM : « smp: 4 cpus online », environ
  36 Kio employés sur chaque autre cœur (noyau de Cranelift construit
  sur l'hôte, trois démarrages).
- **`llvm-vs-clif`** (`scripts/llvm-contre-clif.sh`, 7.4) : noyau de
  Basalte 0.17.2.

| Mesure | LLVM | Cranelift | Écart |
|---|---|---|---|
| texte (octets) | 344 064 | 802 816 | +133 % |
| données constantes (octets) | 47 008 | 96 344 | +105 % |
| données (octets) | 141 800 | 146 384 | +3 % |
| cadres de pile, total (octets) | 104 368 | 421 096 | +303 % |
| plus grand cadre (octets) | 8 176 | 16 744 | +105 % |
| cadre de `objects::init` (octets) | 1 960 | 8 808 | +349 % |
| démarrage jusqu'à `init`, KVM (ms, médiane de 5) | 60 | 61 | +2 % |
| instructions refusées (`check-codegen`) | 0 | 0 | |

  **Décision mécanique (7.4)** : Cranelift dépasse de loin les 10 % (tailles
  et cadres) ; les versions livrées restent construites par LLVM. Le temps
  de démarrage, lui, est le même. Les cadres (`cadres`, même outil :
  descente nette de `rsp` au prologue, sondes de pile comprises, `push`
  comptés) sont la mesure de départ de R9.

### 11.13 Cadres de pile partagés dans Cranelift : R9 (0.20.0)

Cranelift (cg_clif) donnait à chaque variable locale hors SSA son propre
emplacement de pile pour toute la fonction : le cadre était la somme de
tous (`objects::init` : 200 emplacements). LLVM, lui, colore ses
emplacements selon leur durée de vie (marqueurs `lifetime.start/end`).

- **Correctif 0007** (`toolchain/compilateur/0007-cadres-partages.patch`,
  `storage.rs` dans cg_clif) : le MIR dit quand le stockage d'une variable
  est vivant (`StorageLive` .. `StorageDead`), et s'en servir hors de cet
  intervalle est un comportement indéfini. Un flot de données en avant,
  « stockage peut-être vivant » (arêtes de déroulement comprises), donne
  pour chaque bloc ce qui peut être vivant à son entrée ; deux candidats
  sont en conflit s'ils sont peut-être vivants ensemble en un point
  (noté aux entrées de bloc et à chaque `StorageLive`, symétriquement).
  Coloriage glouton, les plus grands d'abord puis par numéro de
  variable : la disposition ne dépend que du MIR (constructions
  reproductibles). Restent à leur emplacement propre : arguments, place
  de retour, variables sans marqueur (vivantes tout du long, comme pour
  `always_storage_live_locals` de rustc), de taille nulle, non dimensionnées
  ou alignées au-delà de 16 octets. `codegen_fn_prelude` prend
  l'emplacement partagé (`CPlace::for_ptr`).
- **Mesures** (noyau de Basalte 0.29.0 construit sur l'hôte par la même
  chaîne, `cadres` corrigé) :

| Mesure | avant | après | Écart |
|---|---|---|---|
| cadres de pile, total (octets) | 493 160 | 374 728 | −24 % |
| plus grand cadre (octets) | 20 904 (`refill_groups`) | 16 680 (`attach_grid`) | −20 % |
| `refill_groups` (octets) | 20 904 | 10 520 | −50 % |
| `objects::init` (octets) | 10 904 | 6 296 | −42 % |
| texte (octets) | 909 312 | 888 832 | −2 % |
| pile employée sur un cœur secondaire (octets) | 36 384 | 19 472 | −46 % |

- **Preuves** : le noyau démarre avec KVM sur 1 et 4 cœurs ; deux
  constructions sont identiques (`repro-diff`) ; `check-codegen` : 0
  refus ; les essais de `silex-as`, `toolchain/controle` et `wild`
  compilés par ce `rustc` (Cranelift) passent en debug et en release ;
  la porte de la chaîne construit Basalte et ses essais sous Silex avec
  ce Cranelift (`kernel-tests-on-silex`, `kernel-on-silex`).
- **`cadres` corrigé** : la boucle de sondes de Cranelift au-delà de
  quelques pages (`mov r11, rsp ; sub r11, N ; … ; jne`) arrêtait la
  mesure au saut : `refill_groups` lisait 4 104 octets pour 20 904. Le
  saut arrière reprend la descente du début de la boucle plus N (essai).
  Les mesures de 11.12, prises avant, sous-estiment donc les grands
  cadres de Cranelift.
- **`check-codegen` corrigé** : Cranelift place ses constantes après le
  code de la fonction (après un `ud2` ici) ; décodées comme du code,
  huit octets de `trap::self_test` donnaient un `faddp` refusé. Les
  octets que le code lit par `[rip + d]` dans sa propre fonction, après
  l'instruction qui les lit, sont désormais des données, sautées (deux
  passes ; essais : constante lue sautée, mêmes octets non lus encore
  refusés). Témoin : un exécutable de l'hôte construit par LLVM garde ses
  6 236 refus.
- **`llvm-vs-clif` après R9** (`scripts/llvm-contre-clif.sh` sur le noyau
  construit sous Silex par la porte de la chaîne, Basalte 0.29.0, `cadres`
  corrigé des deux côtés) :

| Mesure | LLVM | Cranelift | Écart |
|---|---|---|---|
| texte (octets) | 385 024 | 888 832 | +131 % |
| données constantes (octets) | 50 624 | 106 448 | +110 % |
| données (octets) | 149 640 | 146 664 | −2 % |
| cadres de pile, total (octets) | 116 424 | 374 728 | +222 % |
| plus grand cadre (octets) | 8 176 | 16 680 | +104 % |
| cadre de `objects::init` (octets) | 2 104 | 6 296 | +199 % |
| démarrage jusqu'à `init`, KVM (ms, médiane de 5) | 63 | 64 | +2 % |
| instructions refusées (`check-codegen`) | 0 | 0 | |

  Les cadres passent de quatre fois (+303 % en 11.12, sous-estimé) à trois
  fois ceux de LLVM ; la décision de 7.4 ne change pas.
- **`cadres`, opérande en mémoire** : un `sub r, [mém]` dans un prologue
  faisait paniquer la lecture de la borne de sondes (noyau de LLVM) ;
  seule une valeur immédiate compte désormais (essai).
- **Reste de R9** : les copies (cg_clif copie des valeurs entre
  emplacements là où LLVM les fusionne), et les plus grands cadres
  (`attach_grid`, 16 680 octets) ; les versions livrées restent
  construites par LLVM (7.4).

## 12. Laissé aux plans

- Liste exacte des correctifs de `rustc`, `wild`, `jobserver`, `stacker`.
- Protocole du pont `proc_macro` entre `rustc` et le processus d'une
  macro (5.3).
- Format de `silex-as` (sous-ensemble d'instructions et de directives).
- Contenu de `/system/toolchain` et sa taille sur le disque.

## 13. Risques

| N° | Risque | Parade |
|---|---|---|
| R1 | Les dépendances de `rustc` supposent `unix` ou `windows` partout | inventaire chiffré à 5.1 ; correctifs locaux ; point de décision de 5.1 (11) |
| R2 | `sbuild` diverge du comportement de `cargo` | comparaison sur l'hôte contre `cargo build -v` (`sbuild-vs-cargo`, 5.4) ; plan résolu par `cargo metadata` sur l'hôte au départ |
| R3 | Cranelift ne traite pas tout l'assembleur du noyau | `silex-as` ; en dernier lieu, le noyau garde son assembleur dans `global_asm!` en fichiers `.s` assemblés par `silex-as` |
| R4 | Mémoire : les grosses crates dépassent 6 Gio | `codegen-units` et `-j` réduits par `sbuild` (6) ; machine à 16 Gio pour la preuve 5.6 seulement |
| R5 | Non-reproductibilité (ordre de parallélisme, chemins) | options fixées en 7.3 ; `repro-diff` |
| R6 | Construction trop lente pour développer le bureau sur Silex | mesures consignées ; la compilation croisée depuis l'hôte reste possible à tout moment, mêmes sources |
| R7 | cg_clif émet du SSE dans le noyau | `check-codegen` (0.19.0, 11.12) : aucune écriture de l'état étendu ni accès sous `rsp` dans le noyau de Cranelift ; lancé par la porte et par `kernel-on-silex` |
| R8 | Le correctif de `rustc` (statique) grossit au point que chaque montée de version coûte des jours | une seule montée de version, au début de 4.1, puis gel jusqu'à la fin de 5.7 (Q11) ; série mesurée à chaque jalon |
| R9 | Les cadres de pile de Cranelift sont deux à quatre fois ceux de LLVM (noyau : total 421 096 octets contre 104 368, `objects::init` 8 808 contre 1 960) | pile de démarrage avec marge et garde (Basalte 0.17.2) ; piles des autres cœurs avec marge et garde (Basalte 0.25.0, épinglé par 0.27.0 en 0.19.1) : démarrage à 4 cœurs (11.12) ; partage des emplacements dans cg_clif (0.20.0, 11.13 : cadres −24 %, `objects::init` −42 %) ; restent les copies évitées |

## 14. Points à vérifier

- `wild` : formats produits, scripts d'édition de liens (`linker.ld` du
  noyau), parallélisme, déterminisme ; dernière version compatible avec
  la version de Rust épinglée (Q11).
- `rustc_codegen_cranelift` : prise en charge de `asm!` et `global_asm!`,
  déroulement expérimental (`panic = unwind`), sondes de pile (7.4).
- Choix du moteur Cranelift sans option instable (`-Zcodegen-backend`) :
  moteur par défaut de la chaîne reconstruite par `x.py`
  (`codegen-backends = ["cranelift"]` pour la cible), sur l'hôte comme
  sur Silex. **Tranché pour Silex (0.8.0, 11.2)** : moteur lié
  statiquement, inscrit par le programme d'entrée.
- Construction statique de `rustc` (`rustc_driver` en `rlib`) par `x.py`.
  **Tranché (0.8.0, 11.2)** : `rlib` et une édition de liens hors de
  `x.py`.
- Symboles et forme d'un exécutable de macro procédurale lié
  statiquement.
- `memmap2` dans `rustc_metadata` (repli `Vec`). **Tranché (0.8.0)** :
  `rustc_data_structures::memmap` lit en mémoire sur Silex.
- Crate `iced-x86` : licence, encodeur utilisable en `no_std`.
