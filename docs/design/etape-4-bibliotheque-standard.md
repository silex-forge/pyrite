# Pyrite — étape 4 de Silex : la bibliothèque standard de Rust sur Silex (architecture)

Date : 2026-12-07 · Statut : approuvé le 2026-12-08 ; **mis à jour le
2026-12-09** (décisions de stratégie de l'étape 5) ; **le 2026-12-16**
(voie légère du jalon 4.1, 9.1 ; ce qui n'est pas pris en charge, 9.2) · Conception
d'ensemble, index et décisions transversales : dépôt Silex,
`docs/design/2026-12-07-silex-os-design.md` et `docs/design/README.md` ·
Étapes précédentes : conceptions des étapes 2 et 3 (dépôt Silex,
`docs/design/2026-12-07-silex-etape-2-pilotes.md`,
`docs/design/2026-12-07-silex-etape-3-fichiers-terminal.md`) · Suite :
[`etape-5-compilateur.md`](etape-5-compilateur.md) · Étude :
[`../etude/faisabilite.md`](../etude/faisabilite.md) · Plans :
[`../plans/etape-4-0-regles-communes.md`](../plans/etape-4-0-regles-communes.md)
· Questions ouvertes : [`questions-ouvertes.md`](questions-ouvertes.md)

La bibliothèque standard fait partie de **Pyrite**, le projet de la
chaîne de compilation de Silex (Silex est le système, Basalte son noyau,
Jaspe sa boîte à outils graphique).

**Mise à jour du 2026-12-09** : les décisions de l'étape 5 (`rustc`
statique avec Cranelift, `wild`, `silex-as`, macros procédurales en
processus sans capacité, `sbuild` au lieu de `cargo`, voie « LLVM natif »
écartée) changent ici trois points : plus aucun chargement dynamique (2),
la raison de `panic = unwind` (5) et le risque R4 (13). Les points encore
ouverts (emplacement de la couche plateforme Q1, route amont Q2, héritage
de l'espace de noms Q4, disposition de l'espace d'adressage Q13, message
`stack overflow` Q14, version épinglée Q11) sont dans
[`questions-ouvertes.md`](questions-ouvertes.md).

Ce document précise la première moitié de l'ancienne étape 6 de la
feuille de route (« autonomie »), placée par le propriétaire juste après
l'étape 3 : ordre 1 (noyau), 2 (pilotes), 3 (fichiers et terminal),
**4 (bibliothèque standard)**, 5 (compilateur sur Silex), 6 (bureau),
7 (réseau). Un détail d'une spécification ou d'un
outil externe dont nous ne sommes pas sûrs est marqué « à vérifier ».

## 1. Intention

Qu'un programme Rust ordinaire — `fn main()`, `std::fs`, `std::thread`,
`std::process`, `println!` — se construise pour Silex et y tourne, sans
qu'on lui apprenne Silex. Non pas en imitant POSIX, mais en posant `std`
sur l'interface que `rt` donne déjà (étape 3, 4.5) : un chemin n'ouvre
que ce que l'espace de noms du processus contient, un enfant ne reçoit
que les capacités qu'on lui donne. C'est la condition du compilateur sur
Silex (étape 5) et ce qui permet d'écrire le bureau (étape 6) avec des
crates ordinaires.

## 2. Objectifs, non-objectifs, anti-objectifs

### Objectifs

- Une cible `x86_64-unknown-silex` (nom à vérifier contre les règles de
  nommage des cibles de Rust) : ELF 64 bits, exécutables statiques
  indépendants de la position, `panic = unwind`.
- `std` pour cette cible, implémentée au-dessus de `rt` : allocation,
  fichiers, processus, fils, synchronisation, stockage local aux fils,
  temps, arguments, environnement, entrées et sorties standard, aléa,
  déroulement de pile. Réseau : `Unsupported` jusqu'à l'étape 7.
- Un module `std::os::silex` pour ce que Silex a en propre (capacités
  nommées, espace de noms d'un enfant, quotas).
- Une route de construction de la chaîne d'outils, décidée, avec sa
  contradiction avec la règle « Rust stable seulement » dite en clair.
- Des crates ordinaires (de crates.io, vendues) qui se construisent et
  passent leurs tests sur Silex.

### Non-objectifs

- Bibliothèque dynamique `std` partagée (`prefer-dynamic`) ; **aucun
  chargement dynamique** (les macros procédurales de l'étape 5 sont des
  exécutables statiques lancés dans des processus).
- `std::net` réel (étape 7), signaux, terminaux POSIX, `fork`, `exec`,
  liens symboliques, permissions Unix, utilisateurs et groupes.
- `libc` : aucune ; `std` pour Silex n'en dépend pas. C'est aussi ce qui
  écarte la voie « LLVM natif » pour l'étape 5 (étape 5, 2).

### Anti-objectifs

- Une couche POSIX offerte aux programmes.
- Une racine de fichiers globale ou un dossier courant qui donne une
  autorité : un chemin absolu se résout dans l'espace de noms du processus,
  jamais au-delà.
- Un enfant qui hérite des capacités de son parent sans que le parent les
  nomme.

## 3. Architecture

```
  programme Rust ordinaire (fn main, std::fs, std::thread, std::process)
        │
  ┌─────▼──────────────────────────────────────────────────────────────┐
  │ std (rust-lang/rust, version stable épinglée + correctifs Silex)   │
  │   library/std/src/sys/**/silex.rs (Q1)  ──  std::os::silex         │
  └─────┬───────────────────────────────────────────────────────────────┘
        │ appels de fonctions (aucun appel système direct hors de rt)
  ┌─────▼───────────────────────────────────────────────────────────────┐
  │ rt (étape 3) : silex-syscall, silex-rt (tas, bloc de démarrage,      │
  │ espace de noms), silex-spawn, rt::fs, silex-ring, silex-l10n         │
  └─────┬──────────────┬───────────────┬────────────────┬───────────────┘
        │ appels        │ silex-proto-fs │ silex-proto-term│ notifications
     noyau          fs (étape 3)      terminal / log     fin d'enfant
```

`std` ne parle au système que par `rt` : une seule implémentation des
appels système, des protocoles et de l'espace de noms ; `rt` reste la
bibliothèque des services et des programmes `no_std`. Les crates de `rt`
utilisées par `std` sont compilées comme dépendances de `std` (comme
`libc` l'est pour les cibles Unix) : `no_std`, sans `alloc` global imposé,
avec `rustc-dep-of-std` (mécanisme à vérifier dans la version épinglée).

## 4. Ce que `std` demande au système

| Module de `std` | Mise en œuvre sur Silex | Manque à combler |
|---|---|---|
| allocation (`System`) | tas de `rt` ; région réservée portée de 1 Gio à 64 Gio d'adresses virtuelles (pages prises à la demande par `memory_create`, sous quota) | aucun ajout du noyau |
| `fs` | `rt::fs::resolve` sur l'espace de noms (étape 3, 4.3) ; `File` = poignée de fichier du service `fs` ; lecture, écriture, `seek`, `set_len`, `sync_all` (`sync` du domaine), `metadata` (taille, genre, création et modification), `read_dir`, `create_dir`, `remove_*`, `rename` (dans un même préfixe), `copy` | liens symboliques et matériels : `Unsupported` ; permissions : un seul drapeau « lecture seule » ; `File::lock` : `Unsupported` (5) ; `canonicalize` = normalisation dans l'espace de noms |
| `env` | arguments, variables, dossier courant du bloc de démarrage ; `set_var` et `set_current_dir` changent la copie du processus | `current_exe` = chemin du binaire dans l'espace de noms s'il y est, sinon `NotFound` |
| `io` (entrées et sorties standard) | capacités nommées `stdin`, `stdout`, `stderr` : poignées `term` (étape 3) ou extrémités de tuyaux ; à défaut `stdout`/`stderr` → `log`, `stdin` vide | aucun |
| `process` | `Command` → `silex-spawn` : binaire désigné par un chemin de l'espace de noms ; arguments ; environnement copié (comportement ordinaire de `Command`) ; `Stdio::piped` → tuyau ; `Stdio::inherit` → la même capacité que le parent ; **l'enfant reçoit l'espace de noms du parent seulement si `CommandExt::namespace` le dit** (par défaut : `/config`, `/cache`, `/data` du parent et rien d'autre ; règle à revoir, Q4) ; `wait` sur la notification de fin, cause par `process_status` ; `kill` par `process_kill` | aucun ajout du noyau |
| tuyaux | anneau d'octets `silex-ring` dans une `Memory` partagée + deux `Notification` (données, place) ; fin de fichier quand l'écrivain ferme ou meurt (notification de fin) | aucun |
| `thread` | `thread_create` ; pile allouée par `rt` avec page de garde non projetée (débordement = faute du processus, message `stack overflow` : voir Q14) ; `join` par une `Notification` de fin de fil ; `available_parallelism` = processeurs du masque d'affinité (N14) | aucun |
| stockage local aux fils (`thread_local!`, `#[thread_local]`) | bloc TLS de l'ELF (`PT_TLS`) préparé par `silex-spawn` et par `rt` pour chaque fil ; registre `FS` | **N17** (6) |
| synchronisation (`Mutex`, `Condvar`, `RwLock`, `Once`, `park`) | variante *futex* de `std` (la plus rapide, la plus éprouvée) sur `futex_wait` / `futex_wake` du noyau ; `park` / `unpark` sur un mot propre à chaque fil | **N18** (6) |
| temps | `Instant` = `clock_now(Monotonic)` ; `SystemTime` = `clock_now(Utc)` (N5) ; `sleep` = `wait` avec échéance (N4) | précision du battement de 10 ms (6) |
| aléa (graine de `HashMap`) | instruction `RDRAND` (présence vérifiée par CPUID au démarrage de `rt`) ; à défaut, graine de 32 octets écrite par le parent dans le bloc de démarrage (`init` la tire de `RDRAND` ou de la gigue du TSC) | disponibilité de `RDRAND` sous TCG à vérifier |
| déroulement (`panic = unwind`, `catch_unwind`) | crate `unwinding` (Rust pur, MIT / Apache-2.0 — à vérifier ; déjà utilisée par d'autres systèmes pour `std`, à vérifier) lisant `.eh_frame_hdr` | aucun |
| `backtrace` | désactivée en 4.1 (`Unsupported`) ; symbolisation par `gimli` plus tard si utile | — |
| `net` | `Unsupported` ; étape 7 : capacités réseau (`TcpStream::connect` passe par la capacité `net` du processus, politique appliquée par `netsvc`) | — |
| `alloc::alloc::handle_alloc_error` | sortie `OUT_OF_MEMORY` (étape 3, 4.4) | — |

`std::os::silex` : `fs::DirExt::capability()`, `process::CommandExt::{grant(nom, poignée), namespace(préfixe, capacité), quota(…)}`, `io::AsHandle`, accès en lecture au bloc de démarrage.

Localisation (README de Silex, 6 ; étape 3, 14) : les textes propres à `std`
(affichage d'une `io::Error`, message de panique, `stack overflow`) sont
des diagnostics et restent en anglais ; un programme qui montre une
erreur à l'utilisateur la traduit par `silex-l10n` à partir de son code
stable (`io::ErrorKind`), jamais à partir du texte.

## 5. Décisions

| Décision | Raison | Coût si c'est faux |
|---|---|---|
| `std` posée sur `rt`, jamais sur les appels système directement | une seule interface avec le système ; `rt` a été écrite pour cela (étape 3, 4.5) | les crates de `rt` doivent se compiler comme dépendances de `std` (contraintes de `rustc-dep-of-std`) |
| Espace de noms par processus (préfixe → capacité), dossier courant, environnement dans le bloc de démarrage | les chemins de `std` fonctionnent sans racine globale ni autorité ambiante | un programme qui suppose `/home` ou `/tmp` échoue (`NotFound`) ; c'est voulu |
| Un enfant ne reçoit que `/config`, `/cache`, `/data` sauf mention explicite | aucune fuite de capacités par `Command` | les outils de construction (étape 5) doivent nommer ce qu'ils passent ; `rustc` lance `wild` sans `CommandExt` : règle à revoir (Q4, drapeau « héritable ») |
| Attente par adresse (*futex*) dans le noyau (N18) plutôt que par `Notification` par fil | performance (priorité 2) : aucun appel système quand le verrou est libre, réveil ciblé ; variante de `std` la plus éprouvée (qualité) ; privée au processus, donc sans effet sur la sécurité | un ajout du noyau de plus (petit) |
| `File::lock` : `Unsupported` | l'état des verrous exigerait que `fs` sache la mort d'un client | `sbuild` (étape 5) n'en dépend pas : une construction par `/target`, par création exclusive |
| `panic = unwind` par défaut de la cible, par la crate `unwinding` | les programmes construits par LLVM sur l'hôte, `rustc` compris, déroulent ; `catch_unwind` et `#[should_panic]` marchent comme ailleurs. Ce que Cranelift compile sur Silex reste en `panic=abort` tant que son déroulement est expérimental (coût accepté, étape 5, 7.4) ; les macros procédurales n'en ont pas besoin (un processus chacune) | une dépendance tierce de plus dans `std` (relue, licence permissive vérifiée, listée dans `docs/dependencies.md`) |
| Exécutables statiques indépendants de la position | adresses aléatoires sans chargeur dynamique | relocation par `silex-spawn` à chaque lancement (rapide) |
| Route de construction : chaîne d'outils reconstruite depuis la version **stable** épinglée (9) | seule route qui ne livre rien de *nightly* ; c'est aussi celle qu'exige l'étape 5 | construction longue, correctifs à porter à chaque mise à jour |

## 6. Ce que cette étape demande au noyau

N17 et N18 sont déjà demandés par `rt` (étape 3, section 15) ; `std` en dépend directement :

| N° | Ajout | Forme la plus petite | Jalon de l'étape 1 |
|---|---|---|---|
| N17 | Stockage local aux fils | `thread_create` prend une valeur initiale de la base `FS` ; `thread_set_tls(base)` pour le fil courant ; le noyau sauve et restaure `FS_BASE` à chaque changement de contexte. (On n'active pas `FSGSBASE` pour l'espace utilisateur : une seule voie, qui marche sur tout processeur.) | 1.5 (fils) |
| N18 | Attente par adresse, privée au processus | `futex_wait(adresse, valeur attendue, échéance)` : endort le fil si le mot de 32 bits à `adresse` vaut encore `valeur` ; `futex_wake(adresse, n)` réveille au plus `n` fils. Clé = (espace d'adressage, adresse virtuelle) : jamais partagé entre processus (aucun canal entre domaines de confiance) ; table de hachage du noyau par processus, bornée par le quota de pages | 1.5 (fils) |

Le reste vient de l'étape 1 tel que conçu (projection, `memory_protect`,
notifications de fin, `process_status`) et des ajouts N4, N5, N11, N13,
N14. Deux limites connues, sans ajout pour l'instant : la précision de
`sleep` et des échéances (battement de 10 ms ; une minuterie ponctuelle
amenderait 1.3 si une mesure l'exige).

## 7. Modèle d'exécution

- **Fils** : ceux que crée le programme ; `std` n'en crée aucun en
  arrière-plan. Pile de 2 Mio par défaut (8 Mio pour le fil principal),
  page de garde non projetée sous chaque pile.
- **État partagé** : celui du programme, protégé par les primitives de
  `std` (N18). État de `std` pour Silex : table de l'espace de noms et
  environnement derrière un `RwLock` (lus souvent, écrits rarement) ;
  tas de `rt` à **caches par fil** (classes de tailles locales, retour au
  tas commun par lots sous un verrou court) ; aucune autre donnée
  globale modifiable.
- **Mise à l'échelle** : `available_parallelism()` rend le nombre de
  processeurs du **masque d'affinité** du processus (N14), borné par sa
  part de processeur (étape 3, 13.8) : `max(1, min(|masque|, ⌈part ×
  |masque|⌉))` (formule du README de Silex, 5) ; jamais le nombre de cœurs de la machine. Sur un seul cœur,
  tout fonctionne à l'identique (préemption par le noyau).
- **Tests de concurrence** : tests de `std` sur les fils sous QEMU avec
  `-smp 1`, `-smp 4` et `-smp 8` (4.3, 4.5) ; tas par fil vérifié par
  `loom` sur l'hôte (crate de logique pure) et sous Miri.

## 8. Sécurité

`std` ne donne aucune autorité nouvelle : tout passe par les capacités du
processus. Points à surveiller :

- **Chemins** : `..` ne remonte jamais au-dessus d'un préfixe ; un
  préfixe absent rend `NotFound` (et non `PermissionDenied`, pour ne pas
  révéler ce qui existe ailleurs).
- **Environnement** : copié par `Command` comme ailleurs ; il ne porte
  aucune autorité, mais peut porter des secrets : documenté.
- **Graine d'aléa** : si `RDRAND` manque, la graine du parent ne sert
  qu'à `HashMap` ; aucune cryptographie ne doit s'y fier (`getrandom`
  rendra `Unsupported` dans ce cas).
- **Correctifs de `std`** : relus comme du code du noyau (revue du
  propriétaire), tests de `std` exécutés sur Silex (4.5).

## 9. Route de construction et règle « stable seulement »

Construire `std` pour un système nouveau ne se fait pas avec un
compilateur stable tel que distribué. Trois routes :

| Route | Ce qu'elle demande | Avis |
|---|---|---|
| A. `cargo -Zbuild-std` sur une *nightly* épinglée, sources de `library/` corrigées, cible décrite en JSON | une *nightly* pour construire chaque programme de Silex | rapide à itérer ; **contraire à la règle** pour tout ce qui est livré |
| B. **Chaîne d'outils reconstruite** depuis les sources de la version stable épinglée (aujourd'hui 1.96.0) + une série de correctifs (`toolchain/patches/`, dans Pyrite : cible dans `rustc_target`, un fichier `silex.rs` par module de `library/std/src/sys/` plus `sys/pal/silex/mod.rs` — Q1 —, `unwind`), construite par `x.py` sur l'hôte, liée par `rustup toolchain link pyrite` (fait en 0.7.0, `scripts/chaine.sh`) | une construction de `rustc` (longue : à mesurer, de l'ordre de l'heure) à chaque changement de `std` hors boucle rapide | **retenue** : mêmes sources que la stable ; et l'étape 5 l'exige de toute façon pour construire `rustc` pour Silex |
| C. Faire accepter la cible en amont (niveau 3) | une revue en amont ; les utilisateurs d'une cible de niveau 3 construisent quand même `std` par A | à faire plus tard pour réduire la série de correctifs ; ne règle pas la question ; demande de publier la couche de `rt` utilisée par `std` (Q2) |

**Décision : B pour tout ce qui est livré, vérifié par `cargo xtask
check` ou mesuré ; A permis seulement dans la boucle de développement de
`std` elle-même**, comme Miri l'est déjà (`docs/dependencies.md`).

**La contradiction, en clair** : la règle d'avant cet amendement disait
« Rust stable seulement, *nightly* pour Miri ». Avec B, le code du projet continue de
compiler sur une stable, mais les programmes pour Silex sont construits
par **un compilateur que nous reconstruisons et corrigeons**, pas par
celui de `rustup`. Et la construction de `rustc` par `x.py` utilise, par
nature, des fonctionnalités instables sur ses propres sources (mécanisme
d'amorçage de `x.py` : à vérifier dans la version épinglée). **La règle
est amendée ainsi** (décidé : la sécurité et la qualité ne dépendent pas de *nightly* pour ce qui est livré) : « le code du
projet compile sur la stable épinglée ; la chaîne d'outils de la cible
Silex est cette même version stable, reconstruite depuis ses sources avec
les correctifs versionnés du projet ; *nightly* pour Miri et pour la
boucle rapide de `std` seulement ». Sur l'hôte, le noyau, le chargeur et
les cibles `x86_64-unknown-none` et `x86_64-unknown-uefi` restent
construits par la stable ordinaire ; sur Silex (étape 5), seule la chaîne
reconstruite existe et construit tout.

Coût si c'est faux : si la série de correctifs devient lourde à porter
(plus de quelques milliers de lignes hors de `sys/**/silex.rs`), la route C
devient prioritaire ; si la reconstruction est trop lente pour
la vérification locale (`cargo xtask check`), la chaîne d'outils construite est mise en cache
par empreinte de la série de correctifs.

### 9.1 Voie légère du jalon 4.1 (décidé le 2026-12-16)

Le disque de la machine de développement (≈ 27 Gio libres) ne laisse pas
la place d'une construction de `rustc` par `x.py` (« 30GB+ », guide de
`rustc`). Le jalon 4.1 prend donc une voie intermédiaire entre A et B :

- **pas de reconstruction de `rustc`** : le compilateur est celui de la
  chaîne stable épinglée (1.96.0), tel que distribué ;
- **`core`, `alloc` et `std` reconstruites** depuis une copie de
  `library/` (composant `rust-src` de cette même chaîne) sous la série de
  correctifs versionnée `toolchain/patches/` (`scripts/std.sh`) ;
- la cible est décrite en JSON (`toolchain/x86_64-unknown-silex.json`),
  et `scripts/cible.sh` compare ce que `rustc` en lit
  (`--print target-spec-json`) au fichier attendu ;
- **`RUSTC_BOOTSTRAP=1` posé pour ces seules commandes** (`-Zbuild-std`,
  spécification JSON, `--print target-spec-json`, clippy pour la cible),
  jamais dans l'environnement ni pour le code de l'hôte. Raison : c'est
  la seule façon de construire `std` pour une cible inconnue sans
  reconstruire `rustc` ; le compilateur reste celui de la stable, mêmes
  sources que la route B, seul le contrôle des options instables est
  levé. Ni `libc` ni C : `memcpy` et ses voisines viennent de
  `compiler_builtins` (fonctionnalité `mem`) ;
- les dossiers de construction restent sous 10 Gio (mesuré par la porte,
  ≈ 1 Gio en 0.2.0).

La route B (cible intégrée à `rustc_target`, chaîne liée par `rustup
toolchain link`) vient au **jalon 5.1**, qui reconstruit `rustc` de toute
façon ; la série de `library/` s'y reporte telle quelle.

Ce que la `std` de 0.2.0 prend à Silex passe par une seule crate,
`silex-rt-std` (Q1, Q2) : chaque fonction y dit la capacité qu'elle
emploie, aucune ne panique sur une réponse du noyau ; sa logique pure
(découpe des lignes du journal) est essayée sur l'hôte et sous Miri.
Elle prend les appels au noyau dans `basalte-sys`, dépendance possible
de `std` par sa fonctionnalité `rustc-dep-of-std` (exigence A8, publiée
par Basalte 0.11.0 et épinglée depuis Pyrite 0.2.1 ; le correctif
provisoire que Pyrite appliquait à une copie de Basalte est retiré).

Les scénarios QEMU sont démarrés et jugés par `pyrite-banc`
(`crates/pyrite-banc`, outil de l'hôte) sur `gres-banc`, le banc commun
de Grès (règle « Grès d'abord ») ; seule la composition de l'image reste
aux commandes de Basalte (`cargo xtask image`, `cargo xtask esp`).

### 9.2 Ce que la `std` ne prend pas en charge (à jour en 0.7.1)

Tenu à jour à chaque version. « `Unsupported` » : l'appel rend
`io::ErrorKind::Unsupported`, sans panique. « panique » : comportement
générique de `std` pour une plateforme sans cette fonction (message au
journal, puis `abort`, code `EXIT_PANIC`).

| API | Comportement | Jalon prévu |
|---|---|---|
| `std::fs` en lecture | **pris en charge** depuis 0.3.0, sur le service de fichiers d'Ardoise que le manifeste donne au processus (première capacité `endpoint:`, protocole `SFS1`) : `File::open` en lecture, `read`, `seek`, `metadata` (genre, taille, `modified` à l'horloge du service), `read_dir`, `exists`, `canonicalize` ; la racine `/` et le dossier courant sont le sous-arbre donné par le service, `..` au-delà → `NotFound` ; 16 objets ouverts à la fois au plus (borne du service) ; sans service : `Unsupported` | — |
| `std::fs` en écriture : `File::create`, `create_new`, `OpenOptions` avec `write`/`append`/`create`/`create_new`/`truncate`, `write`, `set_len`, `sync_all`, `create_dir`, `create_dir_all`, `remove_file`, `remove_dir`, `remove_dir_all`, `rename`, `copy`, `fs::write` | **pris en charge** depuis 0.9.0, sur le même service (Ardoise 0.16.1) : ce qu'il accorde décide (un sous-arbre en lecture seule refuse toute écriture) ; écrit par messages de 256 octets ; `append` écrit à la taille lue juste avant (pas atomique entre deux écrivains) ; `rename` remplace une cible de même genre ; `remove_file` et `remove_dir` vérifient le genre puis suppriment (deux demandes) ; `sync_all`, `sync_data` valident tout le volume ; `copy` sans droits à recopier ; le dossier temporaire `/tmp` n'existe que si quelqu'un le crée (l'exécuteur d'essais le fait) | — |
| espace de noms (`std::fs` et `std::process`) | **pris en charge** depuis 0.10.0 (Basalte 0.13.0 : bloc de lancement de version 2) : la racine `/` est le service de fichiers du processus, chaque entrée de son bloc de lancement (`/toolchain`…) est servie par son propre service, choisi au préfixe le plus long, composant par composant, après résolution de `.` et `..` (`silex_rt_std::namespace`, essayé sur l'hôte et sous Miri) ; un fichier ouvert garde son service ; renommer d'un service à l'autre : `CrossesDevices` ; une entrée ne paraît pas dans la liste de son dossier parent ; un enfant reçoit les entrées que son parent peut transmettre (drapeau `NAMESPACE_INHERIT` de son lanceur, droit `DUPLICATE`) et celles de `std::os::silex::process::CommandExt::mount(préfixe, poignée, droits)` ; `std::os::silex::env::endpoints()` rend les capacités `endpoint:` d'un service, à monter chez ses enfants | — |
| `std::fs` : dériver une poignée bornée à un dossier (Ardoise `derive`) pour la monter chez un enfant | `Unsupported` (pas d'API) | à la demande |
| `std::fs` : droits (`set_permissions`), dates posées (`set_times`, `set_modified`) | `Unsupported` : Ardoise n'a ni droits par fichier ni dates données par le client ; `permissions().readonly()` est toujours faux | non prévu |
| `std::fs` : `read_link`, `symlink`, `hard_link`, `accessed`, `created`, verrous, `File::try_clone` | `Unsupported` | non prévu |
| `std::env::args` | **pris en charge** depuis 0.5.0 : bloc de lancement de Basalte 0.12.0 (le premier : le nom du programme) ; vide pour un service lancé par `init` | — |
| `std::env::vars`, `var`, `set_var`, `remove_var` | **pris en charge** depuis 0.5.0 : l'environnement du bloc de lancement, copié dans une table du processus que `set_var` et `remove_var` modifient (vide pour un service) | — |
| `std::env::current_dir`, `set_current_dir` | **pris en charge** depuis 0.5.0 : dossier du bloc de lancement (`/` pour un service), gardé par le processus ; `set_current_dir` vérifie auprès du service de fichiers que la cible est un dossier ; les chemins relatifs de `std::fs` partent de lui | — |
| `std::env::split_paths`, `join_paths`, `temp_dir` | **pris en charge** depuis 0.6.1, sans appel au noyau : listes à la Unix (séparateur `:`, un chemin qui le contient est refusé par `join_paths`) ; `temp_dir` rend `TMPDIR`, sinon `/tmp`, qui peut ne pas exister, comme sous Unix (avant : panique, trouvée par les essais d'intégration de `std`) | — |
| `std::env::home_dir`, `current_exe` | `None`, `Unsupported` : Silex n'a ni dossier personnel ni chemin d'exécutable | non prévu |
| `std::time::Instant::now` | **pris en charge** depuis 0.2.1 : horloge monotone du noyau (`clock_now`, aucune capacité), jamais en recul ; depuis 0.6.1, comptée d'une origine placée 2³² s avant le démarrage, pour que `Instant::now() - durée` ne déborde pas dans la première minute de la machine (défaut trouvé par les essais de `std`) ; jusqu'en 0.7.0, chaque lecture était un appel au noyau (0,18 µs avec KVM sans KPTI, 7,9 µs sous émulation avec KPTI sans PCID) ; depuis 0.7.1, `basalte_sys::clock_monotonic` lit le compteur de cycles et la page de l'horloge de Basalte 0.15.0 (A24), sans appel ni capacité, avec repli sur `clock_now` ; la plus grande valeur rendue est gardée (lue d'abord, écrite seulement quand l'horloge avance) : 40 millions de lectures sur 8 fils en 1,2 s avec KVM et 2,3 s sous émulation | — |
| `std::time::SystemTime::now` | **pris en charge** depuis 0.2.1 : heure UTC du noyau ; `UNIX_EPOCH` si le chargeur ne l'a pas transmise (jamais de panique) | — |
| `std::thread::spawn`, `Builder::spawn`, `join`, `scope`, `park`/`unpark`, noms des fils | **pris en charge** depuis 0.4.0 (9.3) : 64 fils vivants au plus (le fil initial en plus ; au-delà `ResourceBusy`), pile de 256 Kio par défaut et de 64 Mio moins le bloc au plus (au-delà `InvalidInput`), payée au quota du processus (refus : `OutOfMemory`) | — |
| débordement de la pile d'un fil | **pris en charge** depuis 0.5.0 (9.4) : le relais de faute du fil (A19) écrit `thread '<nom>' has overflowed its stack` et `fatal runtime error: stack overflow, aborting`, puis `abort` (code `EXIT_PANIC`) ; une autre faute est écrite au journal (`fatal fault: vector …`), puis refaite : le processus meurt pour faute | — |
| `std::thread::available_parallelism` | **pris en charge** depuis 0.5.0 : `system_info` (A18, aucune capacité) ; Basalte 0.12.0 compte 1 cœur pour les fils | — |
| `std::thread::current().id()` | **pris en charge** (compteur de `std`) ; `current_os_id` : `None` (les poignées de fils ne sont pas des numéros) | — |
| `std::thread::sleep`, `yield_now` | **pris en charge** depuis 0.2.1 : `futex_wait` avec échéance sur un mot du processus (aucune capacité), réveil au battement de la minuterie ; `thread_yield` | — |
| `thread_local!`, `#[thread_local]` | **pris en charge** depuis 0.4.0 : variables locales natives (`PT_TLS`, modèle `local-exec`), bloc du fil initial posé par le chargeur de Basalte, celui des autres par `std` ; destructeurs à la fin de chaque fil créé, pas à la fin du fil initial (comme Hermit) | — |
| `Mutex`, `RwLock`, `Condvar`, `Once`, `OnceLock`, `Barrier`, canaux | **pris en charge** depuis 0.4.0 : variantes *futex* de `std`, sans appel au noyau hors contention (`futex_wait` avec échéance absolue, `futex_wake`) | — |
| `std::process::Command` : `spawn`, `status`, `output`, `wait`, `try_wait`, `kill`, `id`, `args`, `env`, `env_clear`, `current_dir`, `Stdio::piped`, `null`, `inherit` | **pris en charge** depuis 0.5.0 (9.4) : le programme est un nom de l'image de démarrage (capacité `boot-image`) ou un chemin lu par `std::fs` ; arguments, environnement et chemins en UTF-8 (sinon `InvalidInput`) ; quota de l'enfant pris sur celui du parent (`CommandExt::quota` ; sinon, depuis 0.11.0, la variable d'environnement `SILEX_CHILD_QUOTA` du parent, en octets ; sinon 16 Mio : `rustc` dote ainsi l'éditeur de liens qu'il lance) | — |
| `Stdio::from(File)`, `Stdio::from(ChildStdout)` (le tuyau d'un enfant vers un autre), `std::io::pipe()`, `ChildStdout::try_clone` | `Unsupported` | non prévu en 4.4 |
| `std::process::id` | **pris en charge** depuis 0.5.0 : identifiant donné par le noyau (`process_status`, page `PROCESS_STATUS_ID`) ; 0 si le noyau refuse | — |
| `std::net` | `Unsupported`, résolution de noms comprise (`ToSocketAddrs` d'un nom d'hôte ; une adresse écrite en chiffres est lue sans réseau) | étape 7 |
| `std::io::stdin` | le tuyau que le parent a relié (`Stdio::piped()`) ; vide sinon (lit 0 octet ; `Stdio::inherit()` ne transmet pas l'entrée du parent) | — |
| `std::random`, clés de `HashMap` | `rdrand` (aucun appel au noyau) ; sans lui, `abort` pour `random`, compteur de cycles pour les clés de `HashMap` (qui ne protègent alors que des collisions provoquées) | — |
| `panic = unwind`, `catch_unwind` | **pris en charge** depuis 0.4.0 pour un programme construit avec `panic = unwind` (la cible le prend par défaut ; les exemples restent en `abort` sauf `std-unwind`) : crate `unwinding` (comme Xous), tables de `.eh_frame_hdr` lues au bloc de contrôle du fil ; panique dans un destructeur pendant un déroulement : `abort` | — |
| `std::backtrace` | non capturée | hors étape 4 |
| `Path::is_absolute`, `std::path::absolute` | **pris en charge** depuis 0.6.0 : chemins à la Unix, `/…` est absolu (avant, faux pour tout chemin : défaut trouvé par les essais Rust sous Silex) | — |
| essais Rust (`cargo test`, crate `test`) | **pris en charge** depuis 0.6.0 (9.5) : `#[test]`, `#[should_panic]`, `#[ignore]`, filtres et options de `libtest` ; sortie coupée à 120 octets par ligne (journal du noyau) ; essais de documentation non lancés (construction croisée) | — |

Pris en charge : `println!`, `eprintln!` (au journal du noyau, une ligne
du journal par ligne écrite quel que soit le découpage des écritures
— depuis 0.3.1 ; un reste sans saut part au `flush` ou à la fin du
processus —, coupée à 120 octets, signée du nom du service ; perdue sans
erreur si le processus n'a pas de capacité `log`), allocation (`Vec`,
`String`, `Box`… sur un tas de 1 Gio d'adresses pris par tranches de
2 Mio ; un refus du noyau mène à `handle_alloc_error`, donc à `abort`),
`process::exit`, `abort`, retour de `main` (code de sortie), panique
(message au journal, puis `abort`, ou déroulement avec `panic = unwind`),
`Instant`, `SystemTime`, `sleep` (depuis 0.2.1), lecture de fichiers
(depuis 0.3.0), fils, variables locales, verrous, déroulement (depuis
0.4.0), arguments, environnement, dossier courant, identifiant, nombre de
cœurs, relais de faute, processus et tuyaux, `std::os::silex` (depuis
0.5.0).

Les fichiers passent par `silex-rt-std` : `fs` (chemins, erreurs, client
du protocole, essayés sur l'hôte et sous Miri contre un faux service au
vrai codage du protocole, honnête, hostile ou mort) et `sys::files`
(l'appel `call` sur la capacité `endpoint:`, droit `SEND`, données dans le
tampon de messages du fil). `ardoise-proto` est une dépendance de
`std` par sa fonctionnalité `rustc-dep-of-std` (exigence A16, publiée par
Ardoise 0.14.1 et épinglée depuis Pyrite 0.3.1 ; le correctif provisoire
de 0.3.0 est retiré).

### 9.3 Fils (depuis 0.4.0)

Un fil a sa **place** de 64 Mio d'adresses, à partir de 1 Tio (loin du
tas, à 512 Gio) ; 64 places. De bas en haut : une page de garde jamais
projetée, la pile, le bloc des variables locales, une page de tampon de
messages ; le reste de la place n'est pas projeté. Pile, bloc et tampon
sont une seule `Memory` (`memory_create` au compte du processus,
`memory_map` par la poignée du processus lui-même), projetée d'un tenant.

- **Variables locales.** La cible a `has-thread-local` et le modèle
  `local-exec`. Le chargeur de Basalte pose le bloc du fil initial
  (exigence A3, variante II : variables sous `FS`, bloc de contrôle à
  `FS` : `fs:0` lui-même, `fs:8`/`fs:16` adresse et taille de
  `.eh_frame_hdr`). Pour un fil créé, `std` lit le `PT_TLS` dans ses
  propres en-têtes de programme (`__ehdr_start`), écrit le bloc à la même
  disposition (`silex_rt_std::tls`, comparée à `basalte-elf` par les
  essais de l'hôte), recopie `fs:8`/`fs:16`, et donne le pointeur de fil
  à `thread_create` (`fs_base` du `ThreadSpec`, l'équivalent de
  `thread_set_tls` au départ du fil).
- **Départ et fin.** Le sommet de la pile porte l'entrée, son argument et
  l'adresse du tampon de messages du fil ; un trampoline aligne la pile
  (`call`), retient le tampon, appelle l'entrée de `std` (qui passe les
  destructeurs des variables locales), puis `thread_exit`. Le noyau
  signale alors la notification de fin, que `join` attend (`wait`).
- **Places réemployées.** Le noyau rend la mémoire d'un objet détruit par
  pas bornés à chaque battement : des créations rapprochées (200 fils
  l'un après l'autre) épuisaient le quota avant que les projections ne
  soient rendues (vu sous QEMU). Une place libre garde donc la projection
  de son dernier fil, réemployée telle quelle par le suivant qui y tient
  (`Slots::claim_for`) : la mémoire gardée est celle du plus grand nombre
  de fils vivants à la fois. Un `JoinHandle` lâché détache la place ; elle
  est rendue par une création suivante une fois le fil fini.
- **Fichiers.** Chaque fil a son tampon de messages : `std::fs` marche
  depuis plusieurs fils à la fois (le `KernelLink` n'est pas `Send`).
- **Attentes.** `sys/pal/silex/futex.rs` : `futex_wait` (échéance
  absolue, jamais 0 ; seule l'échéance rend faux), `futex_wake`,
  `futex_wake_all` (Basalte recommence par pas de `FUTEX_STEP`).

### 9.4 Processus, tuyaux, relais de faute (depuis 0.5.0)

Sur Basalte 0.12.0 (`58998cf`) : chargeur `basalte_sys::spawn`, bloc de
lancement `basalte-manifest::launch`, appel 32
`thread_set_fault_handler`, `process_id`, `cpu_count`.

- **Départ.** `silex_rt_std::sys::start` lit le bloc de départ (service
  lancé par `init`) et le bloc de lancement (programme lancé par un
  autre). Le journal est la capacité `log` ou la poignée nommée `log` ; le
  service de fichiers la première capacité `endpoint:` ou la poignée
  nommée `fs` ; l'image de démarrage la capacité `boot-image` ou la
  poignée nommée `boot`. Arguments, environnement et dossier viennent du
  bloc de lancement.
- **Lancer.** `Command::spawn` trouve l'exécutable (nom dans l'image de
  démarrage, projetée en lecture à 3 Tio à la première demande ; chemin
  lu par `std::fs`), puis appelle le chargeur de Basalte (fenêtre de
  travail de 1 Gio à 2 Tio, un lancement à la fois sous un verrou). Une
  notification de fin par enfant ; `wait` l'attend, puis lit
  `process_status` (code, faute et son adresse par `process_fault`, ou
  mise à mort). `std::os::silex::process::ExitStatusExt::fault` rend le
  vecteur et l'adresse.
- **Ce que l'enfant reçoit.** Seulement des poignées nommées : `log` et
  `fs` si le parent tient le droit `DUPLICATE` sur les siennes (pour un
  service : `log+give`, `endpoint:<service>+give` au manifeste, Basalte
  0.13.0, exigence A22 ; jamais par défaut), les tuyaux de ses flux, et
  celles de `CommandExt::grant`. L'enfant écrit alors lui-même au journal
  du parent et lit par son service de fichiers (scénario `std-process`).
  Sans journal transmissible, une sortie héritée est relayée : un tuyau
  dont un fil du parent recopie le contenu vers sa propre sortie, et
  l'enfant n'a pas de fichiers (scénario `std-process-relais`).
- **Tuyaux.** Un anneau de 64 Kio (`silex_rt_std::ring`, essayé sur
  l'hôte et sous Miri : bouclage, fin, lecteur fermé, en-tête hostile,
  producteur et consommateur concurrents) dans une `Memory` partagée,
  plus deux notifications, « données » et « place » ; projeté dans une
  case de 1 Mio à partir de 4 Tio (64 cases). Fin de fichier : l'écrivain
  pose un drapeau et signale, à sa fin normale (`exit`, `abort`). Le bout
  du parent garde une poignée de l'enfant (lecture d'état) : s'il meurt
  sans fermer, l'attente bornée à 50 ms le voit, la lecture rend la fin
  après les données, l'écriture `BrokenPipe`. La mort d'un parent tue ses
  enfants (démontage de Basalte).
- **Relais de faute.** Chaque fil a une pile de secours (16 Kio statiques
  pour le fil initial, 4 pages au-dessus des messages dans la place d'un
  fil créé) et son relais, posé au départ. Le relais reconnaît une faute
  de page dans une garde de pile (celle du fil initial, au-dessus de son
  tampon de messages, ou celle d'une place), écrit le débordement au
  journal sans prendre de verrou (au tuyau de `stderr` sans journal) avec
  le nom du fil que `std` lui donne, puis `abort`.
- **`std::os::silex`** (instable, `silex_ext`, jusqu'en 0.6.2 ; stable
  depuis 0.7.0, `since = "1.96.0"`, correctif 0016, pour que les
  programmes de Silex s'en servent avec la chaîne de Pyrite sans
  `RUSTC_BOOTSTRAP`) : `io::RawHandle`, `AsRawHandle` pour `Child`,
  `env::named_handle`, `process::CommandExt::{grant, quota}`,
  `process::ExitStatusExt::{fault, killed}`.

### 9.5 Essais Rust sous Silex (depuis 0.6.0, complété en 0.6.1)

`scripts/std.sh <crate> --test [arguments de cargo test]` construit les
essais de la crate pour la cible (`-Zbuild-std` y ajoute la crate
`test`) et donne `scripts/silex-run.sh` à Cargo comme `runner` de
x86_64-unknown-silex. Pour chaque exécutable d'essai, l'exécuteur :

- écrit les arguments dans la section `.pyrite_args` d'une copie de
  `pyrite-lanceur` (exemples/lanceur), par `objcopy --update-section` :
  un service lancé par `init` n'a pas d'autre entrée ;
- compose une image de démarrage : `ardoised`, `pyrite-lanceur` (déclaré
  `log+give`, `endpoint:fs+give`, `boot-image`) et l'exécutable sous le
  nom `test` ; la démarre sous QEMU (KVM, ou émulation avec
  `PYRITE_SANS_KVM=1`) ;
- le lanceur crée `/tmp` sur le volume (depuis 0.9.0 : le dossier
  temporaire de `std`, que des essais emploient) ;
- le lanceur lance `test` avec ses arguments, lui transmet journal et
  fichiers, prend sa sortie et son erreur par des tuyaux et les recopie
  au journal, au débit que lui accorde le manifeste de l'exécuteur
  depuis 0.7.1 (`log:rate=8K`, rafale de 16 Kio, Basalte 0.14.0, A23 ;
  jusqu'en 0.7.0 : 2 Kio par seconde, et le lanceur se cadençait à 1 900
  octets par seconde ; il se cadence au débit accordé, sans quoi le
  noyau refuse des lignes), puis écrit
  `pyrite-run: exit <code>` (101 pour une faute ou une mise à mort) ;
- `pyrite-banc --relais run` rend les lignes du lanceur sur la sortie
  standard et finit avec ce code : Cargo voit l'issue comme sur l'hôte.

Depuis 0.8.0, un gros programme (le `rustc` pour Silex de la chaîne,
étape 5, 11.2) a de quoi tenir : `PYRITE_MEMOIRE` (Mio de la machine,
`pyrite-banc --memoire`), `PYRITE_RESERVE` et `PYRITE_QUOTA` (réserve du
système et quota du lanceur dans le manifeste) et `PYRITE_QUOTA_ENFANT`
(quota de `test`, passé au lanceur en tête de ses arguments sous la forme
`pyrite-lanceur:quota=<octets>`, qu'il retire) ; sans elles, rien ne
change.

Sous émulation, la machine de l'exécuteur a un processeur `max` qui se
dit Intel (`pyrite-banc --processeur-emule`) : le `max` de QEMU se dit
AMD de famille 6, et `getrandom` refuse le `RDRAND` des AMD d'avant la
famille 0x17 (les essais de `memchr` échouaient sans KVM).

`scripts/essais.sh <crate> [--sans-kvm] [--smp <cœurs>]` lance les
essais de la crate sur l'hôte puis sous Silex et compare les deux
listes essai par essai (nom et issue). Les écarts voulus sont écrits
avec leur raison dans `essais/exclusions.txt` : un essai `absent` n'est
compilé que sur l'hôte (`cfg(unix)` dans la crate), un essai `saute`
demande ce que Silex n'a pas et il est sauté des deux côtés. Aucun essai
en échec n'est admis. `scripts/essais-tous.sh` lance toutes les crates,
quatre machines QEMU à la fois, avec KVM sur 1 et 4 cœurs et sans KVM.

| Crate | Essais | Écarts |
|---|---|---|
| `exemples/essais-std` | 18 | — |
| `coretests` (essais de `core`, `rust-src` de la chaîne épinglée) | 2 446 | 1 absent (`printf` de la libc) |
| `alloctests` (essais de `alloc`) | 1 660 | — |
| `stdtests` (essais d'intégration de `std`, `library/std/tests`) | 459 | 7 absents (`cfg(unix)`), 11 sautés : chemin de l'exécutable, plus de 64 fils, deux essais qui supposent Windows hors Unix, un qui ne connaît pas le verrou futex de Silex, et `home_dir` (`instant_monotonic_concurrent`, sauté en 0.6.2 et 0.7.0 faute d'horloge lisible sans appel au noyau, passe depuis 0.7.1 : A24) |
| `memchr` 2.8.3 | 142 | — |
| `hashbrown` 0.17.2 | 114 | 1 absent (allocateur par `mmap`) |
| `regex` 1.13.2 (essais de la bibliothèque) | 7 | — |
| `regex-syntax` 0.8.12 (essais de la bibliothèque) | 147 | 2 absents (`cfg(any(unix, windows))`) |
| `serde_json` 1.0.154 | 143 | 1 sauté (réseau) |
| `smallvec` 1.16.6, `either` 1.19.0, `fnv` 1.0.7 | 63, 8, 1 | — |

Crates de crates.io (essais/crates.txt) : archives vérifiées par leur
somme SHA-256, licences MIT, Apache-2.0 ou Unlicense. Les essais
d'intégration de `regex` ne sont pas dans son archive publiée (modules
`fuzz`, `suite_*` absents) : seuls ceux de sa bibliothèque sont lancés,
complétés par ceux de `regex-syntax`, son analyseur.

**Dépendances d'essai corrigées pour Silex** (essais/crates-corrigees.txt,
correctifs dans `toolchain/crates/`, appliqués par `[patch.crates-io]` à
une copie sous `target/crates/corrigees`, publiés nulle part) :
`getrandom` 0.2.16, 0.3.4 et 0.4.3 ne connaissaient pas Silex
(`compile_error!`) et prennent `rdrand` comme la `std` de Silex ;
`atty` 0.2.14 n'avait pas de `is` hors Unix, Windows, Hermit et wasm32
(un flux n'est jamais un terminal sous Silex) ; `stacker` 0.1.25 prend sa
pile de secours par l'allocateur comme sous Hermit, et non par `mmap` de
la libc.

**Essais de la bibliothèque de Rust** (scripts/bibliotheque.sh) :
`coretests` et `alloctests` tels quels, et une crate `stdtests` qui
reprend les cibles d'essai du manifeste de `std` (une ligne ajoutée :
`#![feature(sync_poison_mod)]`, qui manque à `tests/sync/lib.rs` hors
de `x.py`). Construits sur l'hôte avec `RUSTC_BOOTSTRAP=1`. Les essais
unitaires de `std` (`src/**/tests.rs`) demandent de construire `std`
elle-même comme crate d'essai à côté de la `std` de la cible, ce que
fait `x.py` et que la voie légère (9.1) ne peut pas : ils tournent
depuis 0.7.0 avec la chaîne de Pyrite (`scripts/chaine.sh --essais`,
`x.py test library/std --target x86_64-unknown-silex`, exécuteur
`scripts/silex-run.sh`) : 315 essais unitaires et les essais de
`std/tests`, les mêmes sautés que pour `stdtests` et deux de plus
(résolution de « localhost », 9.2). Le correctif 0015 retire pour Silex,
comme pour Xous, Trusty ou WASI, les modules d'essais qui ne s'y
compilent pas : `fs` (liens symboliques, dossier temporaire
inscriptible), `process` (interpréteur de commandes Unix), `net::tcp`
et `net::udp` (pas de réseau), `os::raw` (`libc` sans types C). `x.py`
demande à libtest une sortie JSON (`-Z unstable-options`), refusée sans
`RUSTC_BOOTSTRAP` dans l'environnement du programme essayé : l'exécuteur
retire ces options et `x.py` juge sur le code de sortie. Les essais de
documentation ne sont pas lancés (`--no-doc`).

Les essais de la `std` ont trouvé deux paniques de la `std` de Silex,
corrigées en 0.6.1 : `env::temp_dir()` et `env::split_paths()`
(génériques d'une plateforme sans fichiers ; correctif 0013), et
`Instant::now() - durée` dans la première minute de la machine
(correctif 0014).

## 10. Cibles mesurables

| Mesure | Cible |
|---|---|
| Binaire « bonjour » (`println!`), optimisé, sans symboles | < 400 Kio (à comparer à Linux) |
| Lancement d'un programme `std` → `main` | < 2 ms |
| `std::fs::write` puis `read` de 1 Mio | < 10 ms hors `sync` |
| `Command::new(...).output()` d'un programme trivial | < 5 ms |
| `Mutex` non contesté | < 50 ns ; contesté entre 8 fils : mesuré et consigné |
| Mémoire d'un programme « bonjour » | < 1 Mio |

## 11. Jalons

Versions de Pyrite : 0.1.0 est la conception ; le jalon 4.N donne
0.(1+N).0. Construits sur l'hôte par la chaîne d'outils B, prouvés sous
QEMU. Chaque jalon a son plan dans [`../plans/`](../plans/) (règles
communes : [`etape-4-0-regles-communes.md`](../plans/etape-4-0-regles-communes.md)).

| Jalon | Version | Contenu | Preuve (scénario QEMU automatique) |
|---|---|---|---|
| [4.1](../plans/etape-4-1-cible-std-minimale.md) | 0.2.0 | Série de correctifs, cible, construction ~~B~~ par la voie légère (9.1) ; `std` minimale (allocation, `stdout`, `exit`, `abort`, `panic = abort` provisoire) ; fils et `thread_local!` natif reportés (A3) | scénario `std-hello` : `std: hello from std` au journal du noyau, code de sortie 0 (livré) ; `std-panique` : message de panique puis `abort` (livré) ; `std-tls` : reporté, exige A3 |
| [4.2](../plans/etape-4-2-fichiers-environnement-temps.md) | 0.3.0 | `fs`, `env`, temps ; espace de noms, dossier courant, environnement dans le bloc de démarrage ; **livré en 0.3.0 : temps, `fs` en lecture seule sur `ardoised` ; `env` vide faute de bloc de démarrage ; écriture à suivre** | scénario `std-fs` : écrire, lire, renommer, lister, supprimer sous `/data` ; `metadata().modified()` à moins de 1 s de `SystemTime::now()` ; `File::open("/system/…")` sans préfixe → `NotFound` ; `..` au-delà de `/data` → `NotFound` ; résultat vérifié hors ligne par `xtask disk ls` |
| [4.3](../plans/etape-4-3-fils-synchronisation-deroulement-alea.md) | 0.4.0 | Fils, synchronisation, `park`, déroulement (`panic = unwind`), aléa | scénario `std-fils` (livré, 1 et 4 cœurs) : fils, `Mutex` (4 × 10 000), `Condvar`, `RwLock`, `Once`, `park`, canaux, `scope`, `thread_local!`, places réemployées, piles bornées, clés de `HashMap` différentes d'un fil à l'autre, fichiers lus par 4 fils ; `std-unwind` (livré) : `catch_unwind`, destructeurs, panique d'un fil, double panique → `abort` ; `std-pile` (livré) : débordement → faute, message `has overflowed its stack` depuis 0.5.0 |
| [4.4](../plans/etape-4-4-processus-tuyaux-os-silex.md) | 0.5.0 | `process`, tuyaux, `std::os::silex` ; **livré en 0.5.0 sans espace de noms (A4) ; journal et fichiers transmis à l'enfant depuis 0.5.1 (A22)** | scénario `std-process` : un parent lance un enfant avec arguments, environnement et sortie en tuyau, lit `bonjour 42`, code de sortie 3 ; l'enfant liste son espace de noms → exactement `/config /cache /data` ; avec `namespace("/src", …)` → `/src` en plus ; **livré** : `std-process` lance `std-enfant` (arguments, environnement, dossier, `stdin`/`stdout`/`stderr` en tuyaux, code 7, 1 Mio par `cat`, faute vue (vecteur 14, adresse), débordement de sa pile, journal et fichiers transmis (0.5.1), `Stdio::null`, `kill`, programme absent) et `std-process-relais` (sans `+give` : sortie relayée, pas de fichiers), avec et sans KVM |
| [4.5](../plans/etape-4-5-tests-crates-ordinaires.md) | 0.6.0 | Exécuteur de tests sous QEMU (`runner` de `cargo` → `xtask`), crates ordinaires vendues ; **livré en 0.6.0 et 0.6.1 : exécuteur `scripts/silex-run.sh`, essais de `coretests` (2 446), `alloctests` (1 660), des essais d'intégration de `std` (457), de `memchr`, `hashbrown`, `regex`, `regex-syntax`, `serde_json`, `smallvec`, `either`, `fnv` et de `essais-std` : hôte = Silex hors écarts écrits, avec KVM sur 1 et 4 cœurs et sans KVM, quatre machines à la fois (9.5) ; essais unitaires de `std` et de documentation non lancés** | scénario `std-tests` : une sélection des tests de `std` (fichiers, fils, processus, collections, formatage) et les tests de `regex`, `serde_json`, `memchr` (vendues pour les tests, licences permissives à vérifier, listées dans `docs/dependencies.md`) passent sur Silex — liste des tests et nombre de réussites comparés à l'hôte ; mesures de 10 consignées dans le CHANGELOG |

À la fin de l'étape : un programme Rust ordinaire, construit sur l'hôte,
tourne sur Silex.

## 12. Laissé aux plans

- Disposition exacte du bloc de démarrage (espace de noms, environnement,
  graine) et numéro de sa version.
- Découpage des correctifs, liste des tests de `std` retenus.
- Choix de `unwinding` contre une autre implémentation, après lecture.

## 13. Risques

| N° | Risque | Parade |
|---|---|---|
| R1 | La série de correctifs grossit au-delà des fichiers `sys/**/silex.rs` | mesure à chaque jalon ; route C (amont) ; garder `std::os::silex` petit |
| R2 | La reconstruction de `rustc` ralentit `cargo xtask check` | cache par empreinte des correctifs ; route A pour la boucle rapide |
| R3 | Des crates supposent `cfg(unix)` ou `cfg(windows)` | inventaire à 4.5 ; correctifs locaux vendus, proposés en amont |
| R4 | Le déroulement de pile ne marche pas sur notre format d'exécutable | `panic = abort` gardé en repli pour les programmes ; `rustc` n'attrape plus de paniques de macros (processus séparés, étape 5), le déroulement n'est donc plus une condition de l'étape 5 |
| R5 | Contention sur les verrous de `std` dans des programmes très parallèles (`rustc`) | mesure à 4.3 avec 8 fils ; N18 évite les appels système sans contention |

## 14. Points à vérifier

- Nom de cible `x86_64-unknown-silex` et règles d'ajout d'une cible de niveau 3.
- Mécanisme `rustc-dep-of-std` pour compiler les crates de `rt` comme dépendances de `std`.
- Interface exacte attendue par la variante *futex* de `std` (`futex_wait` avec échéance, `futex_wake` un ou tous).
- Crate `unwinding` : licence, fonctionnement avec `std`, prise en charge par `library/unwind`.
- Disponibilité de `RDRAND` sous QEMU TCG et avec `-cpu` par défaut.
- Mécanisme d'amorçage de `x.py` (fonctionnalités instables sur ses propres sources) et durée d'une construction complète : **tranché en 0.7.0** (conception de l'étape 5, 11.1 : 23 min sur 12 cœurs, 12,9 Gio).
- Détection d'un débordement de pile (page de garde) pour afficher `stack overflow` (Q14, exigence amont A9).
