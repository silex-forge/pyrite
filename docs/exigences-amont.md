# Exigences amont : ce que Basalte et les étapes 2 et 3 de Silex doivent fournir à Pyrite

Date : 2026-12-09 · Sources : [`etude/faisabilite.md`](etude/faisabilite.md),
code du dépôt Silex au commit `8e32fba` (Silex 0.5.4, branche `jalon-1.6`).
Les chemins `lib/…`, `user/…` désignent ce dépôt ; « É3 », « É4 », « É5 »
les conceptions des étapes 3 (dépôt Silex), 4 et 5
([`design/`](design/)) ; les numéros de jalons 1.x à 3.x sont ceux de
Silex et de Basalte, son noyau.

Ce que Basalte (le noyau) et les étapes 2 et 3 de Silex doivent fournir à
Pyrite, chaque exigence avec le jalon où l'ajouter.

Classement : **bloquant** (le jalon aval ne peut pas être prouvé sans),
**coûteux** (contournable, au prix de performance ou de légèreté),
**à préciser** (une phrase de conception suffit). Le « jalon où
l'ajouter » est le plus tôt possible sans défaire un jalon livré.

## État au 2026-12-16 (Pyrite 0.6.2, Basalte `d28feb5`, v0.13.0, Ardoise `819997f`, v0.14.1)

Le dépôt Silex a été découpé : le noyau, ses crates de `rt`
(`basalte-abi`, `basalte-sys`…) et le chargeur d'exécutables
(`basalte-elf`) sont dans **Basalte** ; `silex-spawn` n'existe dans aucun
dépôt.

| N° | État | Dépôt | Contournement |
|---|---|---|---|
| A3 | **fourni** par Basalte 0.11.0 (`f033be2`) : `PT_TLS` accepté par `basalte-elf::pie`, bloc du fil initial posé par `init` (variante II, `fs:0` lui-même, `fs:8`/`fs:16` = `.eh_frame_hdr`) ; employé depuis Pyrite 0.4.0 (`thread_local!` natif, bloc de chaque fil créé disposé de même, tables du déroulement lues à `fs:8`) | Basalte | aucun |
| A8 | **fourni** par Basalte 0.11.0 (`f033be2`) : fonctionnalité `rustc-dep-of-std` sur `basalte-abi`, `-arch`, `-heap`, `-manifest`, `-sys`, sans `_start` ni gestionnaire de panique sous elle ; épinglé depuis Pyrite 0.2.1 | Basalte | aucun : le correctif provisoire de Pyrite est retiré |
| Bloc de démarrage | **fourni en grande partie** par Basalte 0.12.0 (`58998cf`) : bloc de lancement `basalte-manifest::launch` (arguments, environnement, dossier courant, poignées nommées) écrit par `basalte_sys::spawn`, identifiant par `process_status` ; employé depuis Pyrite 0.5.0. Espace de noms : forme fournie par Basalte 0.13.0 (bloc de lancement v2, `Loader::spawn_in`, `Launch::namespace`, `Launch::inherits`, A4) ; son emploi par `std` attend Ardoise 0.16.0 (sous-arbre servi) | Basalte, Silex | un service lancé par `init` n'a ni arguments ni environnement, et `/` pour dossier |
| A5 | **fourni** par Ardoise (protocole `SFS1` : `Rename` avec `replace`, `OpenFlags::EXCLUSIVE`, servis par `ardoise-serve`) ; employé depuis Pyrite 0.9.0 (`std::fs::rename` remplace, `create_new`), Ardoise 0.16.1 (`1594064`) épinglé | Ardoise | aucun |
| A16 | **fourni** par Ardoise 0.14.1 (`819997f`) : fonctionnalité `rustc-dep-of-std` sur `ardoise-proto`, vérifiée par `scripts/std-dep.sh` d'Ardoise ; épinglé depuis Pyrite 0.3.1 | Ardoise | aucun : le correctif provisoire de Pyrite 0.3.0 est retiré |
| A18 | **fourni** par Basalte 0.12.0 (`58998cf`) : `basalte_sys::cpu_count()` (`system_info`, aucune capacité) ; employé depuis Pyrite 0.5.0 (`available_parallelism`) | Basalte | aucun |
| A19 | **fourni** par Basalte 0.12.0 (`58998cf`) : appel 32 `thread_set_fault_handler(entrée, pile)` ; employé depuis Pyrite 0.5.0 (relais de faute de chaque fil, `has overflowed its stack`) | Basalte | aucun |
| A21 | **fourni** par Basalte 0.13.0 (`d28feb5`) : fonctionnalité `rustc-dep-of-std` sur `basalte-bootimg`, construite par `cargo xtask std-dep` ; épinglé depuis Pyrite 0.5.1 | Basalte | aucun : le correctif provisoire de Pyrite 0.5.0 est retiré |
| A22 | **fourni** par Basalte 0.13.0 (`d28feb5`) : `log+give` et `endpoint:<service>+give` au manifeste donnent la capacité avec `DUPLICATE` (jamais par défaut) ; employé depuis Pyrite 0.5.1 (`std-process` : l'enfant écrit au journal et lit ses fichiers) | Basalte | sans `+give`, `std` relaie la sortie héritée de l'enfant par un tuyau, et l'enfant n'a pas de fichiers (`std-process-relais`) |
| A24 | **fourni** par Basalte 0.15.0 (`5b49db7`), employé depuis Pyrite 0.7.1 : page de l'horloge et `basalte_sys::clock_monotonic` (demandé en 0.6.2) | Basalte | `Instant::now()` sans appel au noyau : `instant_monotonic_concurrent` (40 millions de lectures sur 8 fils) en 2,3 s sous émulation sur un cœur de l'hôte (314 s avant), 1,2 s avec KVM (7 s avant) ; l'essai n'est plus sauté |
| A23 | **fourni** par Basalte 0.14.0, employé depuis Pyrite 0.7.1 : `log:rate=8K` au manifeste (demandé en 0.6.1) | Basalte | l'exécuteur accorde 8 Kio/s au lanceur, qui se cadence à ce débit (quatre fois plus vite) ; sans cadence, des lignes sont encore perdues |
| A26 | **fourni** par Basalte 0.17.2 (`d567399`), employé depuis Pyrite 0.18.0 (demandé en 0.18.0) : `Kernel` construit en place, pile de démarrage avec marge et page de garde | Basalte | le noyau construit par Cranelift sous Silex démarre (scénario `kernel-on-silex`) ; avant, `Kernel::new` (cadre de 32 Kio) débordait la pile de 64 Kio |
| A27 | **fourni** par Basalte 0.25.0 (`de64b0c`), employé depuis Pyrite 0.19.1 par Basalte 0.27.0 (`6a7ecff`) (demandé en 0.19.0) : pile de chaque autre cœur avec marge et page de garde | Basalte | le noyau construit par Cranelift démarre sur 4 cœurs (`kernel-on-silex --smp 4`) ; avant, double faute dans la sonde de pile de `refill_groups` (cadre de 4 104 octets) sur une pile de 16 Kio |
| A28 | **demandé** en 0.20.0 : tas de processus (`ProcessHeap`) qui passe à l'échelle, caches par fil ou arènes, aucun appel système dans le cas courant (Basalte 0.33.1, verrou par futex, mesurée plus lente et non adoptée) | Basalte | `scripts/passage-echelle.sh` : sous KVM, `tas-concurrent` pas plus lent sur 4 cœurs que sur 1 (0.29.0 : 240 / 471 ms ; 0.33.1 : 346 / 1 855 ms) ; le contrôle devient bloquant, memchr sur 4 cœurs dans les délais de la CI |
| A25 | **demandé** en 0.10.0 : des entrées de données dans l'image de démarrage (`xtask image` refuse tout ce qui n'est pas un exécutable : `bad ELF magic`) | Basalte | le volume de `/toolchain` voyage dans une section `.pyrite_volume` de l'exécutable de `pyrite-toolchaind` (ajoutée par `objcopy`), que le service lit dans sa propre entrée |
| A20 | **à préciser** (constat) : la mémoire d'un objet détruit est rendue au quota par pas bornés à chaque battement ; 200 créations et fins de fils rapprochées (264 Kio chacun) épuisaient un quota de 48 Mio sous QEMU | Basalte | `std` garde la projection d'un fil fini pour le suivant (É4, 9.3) ; à dire dans la conception de Basalte (le quota d'un processus qui libère vite peut manquer un moment) |
| A17 | **à préciser** : désigner le service de fichiers d'un client. `std` prend la **première** capacité `endpoint:` de son bloc de départ ; un programme qui appelle aussi un autre service doit la déclarer en premier. À remplacer par l'espace de noms du bloc de démarrage de Silex (A4) | Basalte, Silex | convention écrite dans la conception (É4, 9.2) |

Demandes précises (A3 et A8 satisfaites par Basalte 0.11.0, A16 par
Ardoise 0.14.1, gardées pour mémoire) :

- **A25 (Basalte)** : Pyrite 0.10.0 sert la `std` de la cible et `rustc`
  sous `/toolchain` depuis un volume Ardoise fabriqué sur l'hôte et
  porté par l'image de démarrage. `cargo xtask image --program nom=chemin`
  passe chaque entrée par `basalte_elf::pie::Pie::parse` et refuse un
  volume (`bad ELF magic`). Pyrite demande une option pour des entrées de
  données (`--data nom=chemin`), alignées sur la page comme les autres,
  qu'`init` ne lance jamais et qu'un service lit par sa capacité
  `boot-image`. En attendant, le volume est une section non chargée de
  l'exécutable du service.

- **A24 (Basalte)** : `Instant::now()` coûte un appel au noyau
  (`clock_now`), dont le prix dépend de KPTI et de PCID : mesuré à
  0,18 µs avec KVM sans KPTI, 7,9 µs sous émulation avec KPTI sans PCID,
  et plus de 15 µs sur l'exécuteur de la CI (KVM imbriqué, KPTI sans
  PCID), où 40 millions de lectures dépassent 600 s. Pyrite demande une
  horloge monotone lisible en espace utilisateur, à la manière du vDSO :
  une page en lecture seule projetée dans chaque processus, où le noyau
  publie l'échelle et le décalage du compteur de cycles (`rdtsc`
  invariant) avec un numéro de version pour une lecture cohérente, et
  l'appel `clock_now` en repli quand le compteur n'est pas fiable. `std`
  garderait la lecture jamais en recul qu'elle fait déjà.
- **A23 (Basalte)** : le journal du noyau est borné à 2 Kio par seconde
  (`LOG_BYTES_PER_SECOND`, rafale de 4 Kio, 32 octets comptés par ligne,
  lignes de 120 octets au plus) ; au-delà, `log_write` rend `Busy` et la
  ligne est refusée. C'est juste pour un service qui déraille, pas
  pour l'exécuteur d'essais de Pyrite, dont toute la sortie est le
  résultat : `pyrite-lanceur` la cadence à 1 900 octets par seconde,
  soit une vingtaine de lignes `test … ... ok` par seconde. Pyrite
  demande l'une des deux formes, au choix de Basalte :
  1. **un débit accordé par le manifeste** (`log = 64K/s`, par exemple),
     réservé aux services de rôle `check` ou aux images d'essai ;
  2. **un canal de sortie propre à l'exécuteur** : une capacité (par
     exemple `console`) qui écrit sur un second port série ou sur le port
     de débogage d'ISA de QEMU, sans débit borné ni découpe des lignes,
     accordée seulement par un manifeste d'essai.
  Dans les deux cas, `pyrite-banc --relais` lit déjà les lignes et le code
  annoncé ; le lanceur perdrait son cadencement.

- **A18 (Basalte)** : nombre de cœurs en marche lisible par tout
  processus, sans capacité (un mot du bloc de départ, ou un genre de
  `clock_now`/`system_stats` ouvert) ; `std` en fera
  `available_parallelism`, borné par la part de processeur du processus
  (É4, 7).
- **A19 (Basalte)** : une faute de page d'un fil rapportée au processus
  lui-même avant sa fin (notification de faute, ou fil de secours), au
  moins l'adresse fautive et le fil : `std` y reconnaîtra la page de garde
  d'une place de fil et écrira `thread '<nom>' has overflowed its stack`.

- **A16 (Ardoise)** : fonctionnalité `rustc-dep-of-std` sur
  `ardoise-proto` (`core = { package = "rustc-std-workspace-core",
  optional = true }`), vérifiée par la porte d'Ardoise (construction
  comme dépendance de `std`, à la manière de `cargo xtask std-dep` de
  Basalte). Le correctif provisoire de Pyrite en est une mise en œuvre
  complète (neuf lignes de `Cargo.toml`, aucun code).

- **A3 (Basalte)** : accepter `PT_TLS` dans `basalte-elf::pie` (taille,
  alignement ≤ 4 Kio, `.tdata` dans un segment chargé, `p_memsz ≥
  p_filesz`) et préparer le bloc TLS du fil initial au chargement
  (variante II d'x86-64 : `fs:0` pointe sur lui-même) ; essais de l'hôte
  et Miri sur des ELF fabriqués.
- **A8 (Basalte)** : fonctionnalité `rustc-dep-of-std` sur les cinq
  crates ci-dessus (`core = { package = "rustc-std-workspace-core",
  optional = true }`), et, sous elle, ni `_start` ni `#[panic_handler]`
  dans `basalte-sys` ; vérifiée par la porte de Basalte (construction
  avec `-Zbuild-std=core` sous cette fonctionnalité). Le correctif
  provisoire de Pyrite en est une mise en œuvre complète.

## Les cinq plus importantes

| N° | Exigence | Constat | Jalon où l'ajouter | Aval | Gravité |
|---|---|---|---|---|---|
| **A2** | **Espace d'adressage de plusieurs Gio sans épuiser la table des projections** : une projection de N × 2 Mio contiguë dans une même `Memory` = **un seul** enregistrement (fusion à l'insertion), ou table plus grande ; preuve : un processus projette 7 Gio par tranches de 2 Mio + 10⁵ petites croissances de tas, puis meurt, sous `-smp 8` | `MAX_MAPPINGS = 4096` (`lib/uspace/src/lib.rs`) ; `MAX_MAP_PAGES = 512` et « un enregistrement de projection par tranche de 2 Mio » (conception d'ensemble, 6.3, *Travail non borné sous le verrou*) → plafond 8 Gio, atteint bien avant par fragmentation ; la conception d'ensemble (6.2) laisse « à vérifier au jalon 1.5 : des espaces d'adressage de plusieurs Gio » | **1.8** (qui doit déjà borner la mort d'un processus « qui parcourt tout son espace sous le verrou ») | 4.1 (tas de 64 Gio réservés), 5.2+ (`rustc` à plusieurs centaines de Mio, `wild`) | bloquant |
| **A1** | **Images partagées en lecture seule** : `fs` rend, pour un fichier d'un domaine en lecture seule (`/system`), une `Memory` scellée en lecture seule partagée entre lecteurs ; `silex-spawn` projette le texte et les données constantes d'une image depuis cette `Memory` (un exemplaire par machine) et ne copie que les segments inscriptibles | `silex-spawn` crée « une `Memory` par segment (copie, droits W^X) » (É3, 5) et « lit l'image par le service de fichiers dans une `Memory` à lui » ; `rustc` statique ≈ 100 Mio (non sourcé, mesuré en 5.1), lancé une fois par crate (des centaines par construction) | **3.3** (`fs` : méthode `map_readonly`) et **3.1** (`silex-spawn` : cache d'images par identité de fichier) | 5.2 (cible < 1 s), 5.4, 5.5 ; aussi lecture des `.rlib` | coûteux (bloquant pour les cibles de temps) |
| **A4** | **Règle d'héritage de l'espace de noms par un enfant**, écrite dans le format du bloc de démarrage : drapeau « héritable » posé par le lanceur ; s'il est posé, un enfant lancé par `Command` reçoit par défaut tout l'espace de noms du parent (jamais plus) ; sinon, rien hors les entrées et sorties | É4 (4) : par défaut « `/config`, `/cache`, `/data` du parent et rien d'autre » ; É5 (3) : « `cargo` … lance (silex-spawn, mêmes préfixes) » ; un `rustc` non modifié lance `wild` sans `CommandExt::namespace` → `wild` ne voit pas `/target` (voir [`questions-ouvertes.md`](design/questions-ouvertes.md), Q4) | **3.1** (format du bloc de démarrage, versionné) ; shell `run --ns … --inherit` en **3.6** | 4.4, 5.2 | bloquant |
| **A3** | **`PT_TLS` accepté** par le chargeur d'exécutables indépendants de la position (taille, alignement, `.tdata`/`.tbss`) et **`PT_GNU_EH_FRAME` noté** dans le bloc de démarrage | `lib/elf/src/pie/mod.rs` : « ni `PT_TLS`, ni `PT_INTERP` » et `PT_TLS => return Err(ElfError::ThreadLocal)` | **3.1** (`silex-spawn` ; le chargement d'`init` par le noyau peut continuer de refuser `PT_TLS`) | 4.1 (`std-tls`), 4.3 (déroulement) | bloquant |
| **A5** | **silexfs : `rename` qui remplace atomiquement une cible existante**, création exclusive (`create_new`) atomique, dates de modification en ns strictement croissantes à chaque écriture validée | É3 (9.2) : `rename(nom, dossier_cible, nouveau_nom)` sans mot sur une cible existante ; `sbuild` et `rustc` écrivent dans un fichier temporaire puis renomment (non sourcé pour `rustc` : à vérifier) ; le verrou « une construction par `/target` » d'É5 (4) demande une création exclusive | **3.4** (écriture, lots) | 4.2, 5.4 | bloquant (5.4) |

### A1 mesurée (Pyrite 0.11.2)

Le scénario `rustc-silex` (`exemples/compilation`) compile et lie
`bonjour.rs` sous Silex, puis relit par `std::fs`, au service de la
chaîne (`pyrite-toolchaind`, messages de 256 octets), ce que `rustc` et
`wild` lisent :

| Mesure | Avec KVM | Sans KVM |
|---|---|---|
| `rustc bonjour.rs` (lancement, compilation, édition des liens par `wild`) | 39,6 s | 198,0 s |
| lire l'exécutable `rustc` (82,7 Mo), que le lanceur lit pour le lancer | 16,9 s (43 %) | 84,8 s (43 %) |
| lire `rustc`, `wild` et les 74 fichiers de la `std` de la cible (205 Mo) | 40,8 s | 202,7 s |
| débit de lecture | 4,9 Mo/s | 1,0 Mo/s |

Lire ces fichiers prend autant que toute la compilation : `rustc` lit
son exécutable puis, pour `std`, le `rmeta` de chaque crate dont elle
dépend (`core.rmeta` fait à lui seul 61,7 Mo), et `wild` lit les `rlib`.
Le calcul propre (analyse, Cranelift, édition des liens) n'est pas
séparable de la lecture par cette mesure ; il tient dans l'écart, de
l'ordre de quelques secondes. **Ce qu'A1 ferait gagner** : l'exécutable
projeté depuis une `Memory` partagée en lecture seule au lieu d'être lu
puis copié, 17 s (avec KVM) par lancement de `rustc` ; avec la même
projection pour les `rmeta` et les `rlib` (lecture seule de `/toolchain`,
« aussi lecture des `.rlib` » ci-dessus), l'essentiel des 23 s
restantes. Une construction lance `rustc` une fois par crate : sans A1,
chaque crate paie au moins ces 17 s.

## Les autres

| N° | Exigence | Constat | Jalon | Aval | Gravité |
|---|---|---|---|---|---|
| A6 | Disque de données ≥ 32 Gio (sources, `/system/toolchain`, `/target` de tout l'espace de travail) ; `xtask disk build --size` ; débit de `virtio-blk` et du cache de `fs` mesuré sur 10⁵ petits fichiers | construire `rustc` : « 30GB+ of free disk space » (guide `rustc`) ; ici seulement l'espace de travail Silex, mais `target/` de *debug* + *release* de tout le dépôt (à mesurer sur l'hôte dès maintenant : `du -sh target`) | 3.2 (`xtask disk`), étape 2 (débit de `virtio-blk`) | 5.4–5.7 | coûteux |
| A7 | Piles : `rt` alloue 8 Mio pour le fil principal, 2 Mio par fil (É4, 7) ; **aucune réservation de 256 Mio** (port de `stacker` par allocation, [`faisabilite.md`](etude/faisabilite.md) 3.1 ; Q5) | décision 12 de la conception d'ensemble : « une réservation de 256 Mio coûte 256 Mio de quota même inutilisée (cargo -j 8 : 2 Gio de piles) » | conception d'É5 (4) à corriger ; rien au noyau | 5.1 | à préciser |
| A8 | Crates de `rt` utilisables comme dépendances de `std` : `no_std`, **sans dépendance tierce**, fonction `rustc-dep-of-std` (`rustc-std-workspace-core`), aucun `#[global_allocator]` ni `#[panic_handler]` dans les crates partagées (seulement dans `silex-rt` pour les programmes `no_std`) | précédent `moto-rt` dans `library/std/Cargo.toml` @1.96.0 | **3.1** : `xtask check` construit les crates de `rt` en mode `rustc-dep-of-std` | 4.1 | bloquant (évitable si fait tôt) |
| A9 | Adresse de la faute et `rip` rendus au parent par `process_status` (cause `FAULT`), pour que le shell affiche « dépassement de pile » quand l'adresse tombe dans une page de garde | sans signaux, l'enfant ne peut pas écrire `has overflowed its stack` lui-même ; É4 (4, fils) : « à vérifier » | **1.7** (mort d'un processus et relance) | 4.3 (`std-stack`) | à préciser |
| A10 | Machine de test : `-cpu` qui expose `RDRAND` (et une variante sans, pour le repli) ; 8 Gio, 8 vCPU | É4 (14) : « Disponibilité de `RDRAND` sous QEMU TCG » | maintenant (`xtask`) | 4.3 | à préciser |
| A11 | Cadre de lancement de binaires construits dans `/target` (`run --dev`) **et** par un outil (un `rustc` lance `wild`, un `sbuild` lance un `build.rs` fraîchement construit) sans invite à chaque lancement | É5 (9) : « Les binaires construits sur Silex ne sont pas exécutés sans autorisation de plus » ; `build.rs` et macros sont lancés des centaines de fois | **3.6–3.7** (shell, `permd`) : une autorisation « outil de construction » qui couvre ses descendants, dans ses quotas | 5.2–5.5 | bloquant (5.4) |
| A12 | Nombre de processus et de fils simultanés d'une construction : `-j 8` → 8 `rustc` + leurs macros + `wild` (fils `rayon`) ; quotas d'objets du noyau (slab par compte) dimensionnés pour ≈ 200 fils et ≈ 50 processus sous une session | aucune borne écrite dans la conception pour les fils par processus (non trouvée) | **1.8** (mesure), **3.7** (quotas) | 5.4 | à préciser |
| A13 | Latence de lancement d'un processus < 5 ms (É4, 10) mesurée dès 3.1 avec une image de 50 Mio | dépend d'A1 | 3.1 | 4.4, 5.x | coûteux |
| A14 | Horloge : rien de plus (battement de 10 ms accepté) ; dates de fichiers en ns depuis `clock_now(Utc)` | É4 (6) ; silexfs (É3, 8.3) | — | — | — |
| A15 | Pas de `fork`/`exec`, pas de `mmap` de fichiers inscriptibles, pas de grandes pages pour l'utilisateur, pas de générateur d'aléa dans le noyau : **non nécessaires** (repli `Vec` de `rustc`, `spawn`, `RDRAND`) | [`faisabilite.md`](etude/faisabilite.md) 3.1, 1.4 | — | — | — |

## Calendrier résumé

- **Jalon 1.7** : A9.
- **Jalon 1.8** : A2 (fusion des projections, mort bornée), A12 (mesure).
- **Étape 2** : débit `virtio-blk` (A6).
- **Jalon 3.1** : A3, A4 (format du bloc de démarrage), A8, A13, cache
  d'images (A1, côté `silex-spawn`).
- **Jalon 3.3–3.4** : A1 (côté `fs`), A5, A6.
- **Jalons 3.6–3.7** : A4 (shell), A11, A12 (quotas).
