# Étapes 4 et 5 — étude de faisabilité sourcée

Date : 2026-12-09 · Statut : étude de recherche, sources lues le
2026-12-09 · Portée :
[`etape-4-bibliotheque-standard.md`](../design/etape-4-bibliotheque-standard.md) (« É4 »),
[`etape-5-compilateur.md`](../design/etape-5-compilateur.md) (« É5 »), dans
leur version d'avant les décisions du 2026-12-09 (les sections citées
d'É4 et d'É5 renvoient à cette version ; les conceptions à jour disent ce
qui a changé). Les chemins `lib/…`, `user/…`, `boot/`, `xtask` désignent
le dépôt Silex.

Convention : chaque fait décisif porte sa source et la date de lecture
(toutes lues le 2026-12-09 sauf mention). « Non sourcé » = déduction ou
souvenir non vérifié ici ; à prouver par le jalon qui s'en sert. Les
références `rust-lang/rust@1.96.0` désignent l'étiquette de la version
stable épinglée par le dépôt Silex (`rust-toolchain.toml` : `channel = "1.96.0"`).

## 0. Résumé

- **`std` pour Silex est faisable et a un précédent presque identique** :
  Motor OS (micro-noyau en Rust pur, x86-64, ELF, sans `libc` pour Rust)
  a sa cible `x86_64-unknown-motor` **dans l'arbre de `rust-lang/rust`
  1.96.0** (niveau 3), avec une `std` posée sur une crate d'exécution
  publiée (`moto-rt`, dépendance `rustc-dep-of-std`). C'est exactement
  l'architecture d'É4 (`std` sur `rt`).
- **`rustc` natif sans C++ est plausible mais pas prouvé par un tiers** :
  Motor OS héberge `rustc` **avec LLVM** (au prix d'une `libc` C — mlibc —
  et de la `libc++` de LLVM). Personne, à notre connaissance, n'héberge
  `rustc` + Cranelift sur un système non Unix (non sourcé). Les briques
  existent : moteur Cranelift intégrable comme moteur **par défaut** par
  `x.py` sans option instable, `wild` (éditeur de liens en Rust,
  MIT/Apache-2.0), repli `Vec` de `rustc` pour les fichiers projetés.
- **Deux décisions d'É5 sont à changer dès maintenant**, toutes deux avec
  un précédent : (1) macros procédurales **en processus séparés** qui
  échangent les messages du pont `proc_macro` par tuyaux (Motor OS / Lorry)
  plutôt qu'un chargeur dynamique `rt::dl` ; (2) **`sbuild` d'emblée**
  plutôt qu'un `cargo` amputé (Motor OS n'a pas de `cargo` natif ; `cargo`
  dépend sans option de `curl`, `libgit2` et `gix`).
- **Le risque le plus sous-estimé est le noyau compilé par Cranelift** :
  la cible `x86_64-unknown-none` est à flottants logiciels sans SSE, alors
  que `rustc_codegen_cranelift` déclare toujours `sse`/`sse2` sur x86-64.

## 1. Porter `std` : ce qu'exige une cible `x86_64-unknown-silex`

### 1.1 Cible intégrée ou JSON

- Le guide des développeurs de `rustc` part d'une spécification JSON
  (`rustc -Z unstable-options --print target-spec-json`) puis l'intègre
  dans le code ; une fois intégrée, `x.py` la prend pour `--host` et
  `--target`. Source :
  <https://rustc-dev-guide.rust-lang.org/building/new-target.html>.
- Une cible JSON exige `-Zunstable-options` partout où elle est nommée
  (commentaire du code de `rustc_codegen_cranelift` : « JSON targets
  currently require `-Zunstable-options` », `src/global_asm.rs`, branche
  `main` : <https://github.com/rust-lang/rustc_codegen_cranelift/blob/main/src/global_asm.rs>).
  **Conséquence** : la règle « stable seulement » d'É4 (9) impose une
  **cible intégrée** (fichier `compiler/rustc_target/src/spec/targets/x86_64_unknown_silex.rs`
  dans la série de correctifs), jamais un JSON, pour tout ce qui est livré.
- Modèle à copier : `x86_64_unknown_motor.rs` @1.96.0 :
  `code_model = Small`, `position_independent_executables = true`,
  `static_position_independent_executables = true`,
  `relocation_model = Pic`, `dynamic_linking = false`,
  `crt_static_default = true`. Source :
  <https://github.com/rust-lang/rust/blob/1.96.0/compiler/rustc_target/src/spec/targets/x86_64_unknown_motor.rs>.
  Pour Silex : en plus `has_thread_local = true` (modèle *local-exec*,
  `FS`), `panic_strategy = Unwind`, `linker_flavor = Gnu(Cc::No, Lld::No)`
  avec `linker = "wild"` (non sourcé : forme exacte à tester en 5.1),
  `eh_frame_header = true`.
- Nom : la politique des cibles exige un nom cohérent avec l'existant
  (`<arch>-<vendor>-<os>`), un mainteneur désigné, aucune charge sur les
  autres cibles, et une licence libre. `x86_64-unknown-silex` est conforme
  (même forme que `-motor`, `-hermit`, `-redox`). Source :
  <https://github.com/rust-lang/rust/blob/1.96.0/src/doc/rustc/src/target-tier-policy.md>.

### 1.2 Organisation actuelle de la couche plateforme

Fait décisif : **la couche plateforme n'est plus un seul dossier `pal/`**.
@1.96.0, `library/std/src/sys/` contient des modules par fonction, chacun
avec un fichier par plate-forme :
`alloc/ args/ env/ fs/ io/ net/ os_str/ path/ pipe/ process/ random/
stdio/ sync/ thread/ thread_local/ time/ personality/ exit.rs
backtrace.rs …`, et `pal/` ne garde que l'amorçage et les restes
(`pal/motor/mod.rs` : 47 lignes ; `pal/hermit/` : `futex.rs`, `mod.rs`).
Source : API GitHub, `contents/library/std/src/sys?ref=1.96.0` et
sous-dossiers (lu le 2026-12-09).

Rythme de changement (coût de suivi) : @1.80.0 (juillet 2024), `sys/`
ne contenait que `pal os_str path personality sync thread_local` et
`pal/hermit/` 13 fichiers ; @1.88.0, 2 à 5 fichiers. Même source, refs
`1.80.0` et `1.88.0`. **Une série de correctifs posée sur `pal/` en 2024
aurait été réécrite deux fois en deux ans.** É4 (9, route B) écrit encore
« `library/std/src/sys/pal/silex` » : c'est faux pour 1.96 (voir
[`questions-ouvertes.md`](../design/questions-ouvertes.md), Q1).

Modules à fournir pour Silex (fichier `silex.rs` dans chaque dossier, ou
sélection d'une variante générique existante) :

| Module `sys/` | Variante | Primitif Silex | État |
|---|---|---|---|
| `alloc` | `silex.rs` → `GlobalAlloc` de `rt` | `memory_create` + `memory_map` | existe (1.4) ; voir exigences amont A2 (table des projections) |
| `args`, `env` | `silex.rs` sur le bloc de démarrage | bloc de démarrage (É3, 4.3) | conçu (3.1) |
| `os_str`, `path` | `bytes` (comme Unix) ; séparateur `/` | — | variante générique existante |
| `fs` | `silex.rs` sur `rt::fs` | `silex-proto-fs` | conçu (3.3, 3.4) ; renommage qui remplace : à préciser (amont A5) |
| `io` | `is_terminal` : `term` si la capacité `stdout` est une session | — | à écrire |
| `stdio` | `silex.rs` | capacités `stdin/stdout/stderr` | conçu |
| `pipe`, `process` | `silex.rs` sur `silex-spawn` + `silex-ring` | `process_create/grant/start`, notification de fin | conçu ; héritage d'espace de noms : Q4 |
| `thread` | `silex.rs` | `thread_create`, `ThreadSpec`, `thread_exit` | **existe** (`user/sys/src/lib.rs`) |
| `thread_local` | variante `native` (`#[thread_local]`) + destructeurs `guard` | `thread_set_tls`, `FS_BASE` (N17) | **existe** ; `silex-elf` refuse encore `PT_TLS` (amont A3) |
| `sync` | variantes **`futex`** (mutex, condvar, rwlock, once, parking) | `futex_wait`/`futex_wake` (N18) | **existe** ; liste `cfg_select!` de `sys/sync/mutex/mod.rs` à étendre |
| `time` | `silex.rs` | `clock_now(Monotonic/Utc)` | existe ; battement 10 ms |
| `random` | `silex.rs` : `RDRAND` | aucun appel noyau (décision 8 de la conception d'ensemble) | voir 1.4 |
| `net` | `unsupported` | — | étape 7 |
| `backtrace` | désactivé | — | — |
| `personality` + crate `unwind` | `gcc.rs` (DWARF) + crate `unwinding` | `.eh_frame_hdr` | voir 1.5 |

Futex : la variante `futex` de `std` attend `futex_wait(&Atomic<u32>,
expected, Option<Duration>) -> bool` (faux seulement à l'échéance),
`futex_wake -> bool`, `futex_wake_all`, et les types `Futex`,
`Primitive = u32`, `SmallFutex`. Modèle : `sys/pal/hermit/futex.rs`
@1.96.0 (<https://github.com/rust-lang/rust/blob/1.96.0/library/std/src/sys/pal/hermit/futex.rs>).
Les cibles futex sont énumérées en clair (`target_os = "motor"`,
`"hermit"`, …) dans `sys/sync/mutex/mod.rs` @1.96.0. L'interface Silex
(`futex_wait(word, value, deadline_abs)` → `Ok`/`TimedOut`/`WouldBlock`,
`futex_wake(word, n)`) couvre tout : durée relative → échéance absolue
monotone ; `WouldBlock` → `true`. **Aucun ajout au noyau.**

### 1.3 Dépendance de `std` envers `rt` (`rustc-dep-of-std`)

- Précédent exact : `library/std/Cargo.toml` @1.96.0 :
  `[target.'cfg(target_os = "motor")'.dependencies] moto-rt = { version = "0.16", features = ['rustc-dep-of-std'], public = true }` ;
  Hermit : `hermit-abi = "0.5.0"`. Source :
  <https://github.com/rust-lang/rust/blob/1.96.0/library/std/Cargo.toml>.
- Contrainte : dans l'arbre amont, une dépendance de `std` vient de
  crates.io (version figée dans `library/Cargo.lock`). Hors arbre (route B
  d'É4), une dépendance par chemin dans la série de correctifs suffit ;
  la route C (amont) exigera de **publier** la crate (`silex-rt-std` ou
  équivalent) — incompatible avec « dépôt publié après l'étape 6 »
  (É5, 5). Voir Q2.
- La crate doit être `no_std`, sans `alloc` global, dépendre de
  `rustc-std-workspace-core` sous la fonction `rustc-dep-of-std` (non
  sourcé dans le détail ; à copier de `moto-rt`). Les crates de `rt`
  d'É3 (`silex-syscall`, `silex-rt`, `silex-spawn`, `silex-ring`) doivent
  donc être **sans dépendance tierce** (déjà le cas : É3, 4.2) et
  compilables sous ce régime : à tester dès 3.1 (exigence amont A8).

### 1.4 Aléa

Pas de générateur dans le noyau (conception d'ensemble, décision 8 : « aucun
générateur dans le noyau ; `rdrand` en mode utilisateur »). `sys/random`
@1.96.0 a déjà des variantes par OS (`motor.rs`, `hermit.rs`, `uefi.rs`…) :
`silex.rs` = `RDRAND` avec 10 essais (recommandation d'Intel, non sourcé
ici) ; sans `RDRAND`, `getrandom` → `Unsupported` comme le prévoit É4 (8).
`RDRAND` sous QEMU TCG : exposé par `-cpu max` (non sourcé) ; la machine
de test doit le fixer.

### 1.5 Déroulement de pile

- `library/unwind/Cargo.toml` @1.96.0 utilise **déjà** la crate
  `unwinding` (0.2.7, fonctions `rustc-dep-of-std`, `unwinder`,
  `fde-custom`) pour `target_os = "xous"`. Source :
  <https://github.com/rust-lang/rust/blob/1.96.0/library/unwind/Cargo.toml>.
  → point « à vérifier » d'É4 (14) tranché : la crate est acceptée dans
  `std` amont, licence MIT OR Apache-2.0 (badge et `Cargo.toml` de la crate,
  <https://github.com/nbdd0121/unwinding>).
- Fonctions de recherche des FDE : `fde-custom` (le programme fournit
  `set_custom_eh_frame_finder`), `fde-gnu-eh-frame-hdr`
  (`__executable_start`, `__etext`, `__GNU_EH_FRAME_HDR`), `fde-static`.
  Source : README d'`unwinding`. **Recommandation** : `fde-custom`, la
  recherche lisant `PT_GNU_EH_FRAME` que `silex-spawn` note dans le bloc de
  démarrage — indépendant de l'éditeur de liens (wild ou LLD).
- Motor OS a fait le même choix (« pure Rust unwinder in the standard
  Motor OS sysroot », `panic=unwind` par défaut). Source :
  <https://github.com/moturus/motor-os/blob/main/docs/build-rustc.md>.

### 1.6 `build-std`

`-Zbuild-std` reste instable (non re-vérifié dans ce document ; marqué
instable dans le livre de Cargo, section « Unstable Features »). É4 (9)
le réserve à la boucle rapide : conforme.

### 1.7 Ce qui manque au noyau pour `std`

Rien de nouveau au sens des appels (N17, N18 sont livrés :
`thread_set_tls`, `futex_wait`, `futex_wake` dans `user/sys/src/lib.rs`).
Manques réels, tous **hors appels** : `PT_TLS` refusé par
`lib/elf/src/pie/mod.rs` (`PT_TLS => Err(ElfError::ThreadLocal)`), la
table de projections bornée (`MAX_MAPPINGS = 4096`, `MAX_MAP_PAGES = 512`)
— voir [`exigences-amont.md`](../exigences-amont.md).

## 2. Fork ou non

| Projet | Où vit `std` | Ce qu'ils maintiennent hors amont | Source |
|---|---|---|---|
| Motor OS | **amont** (`x86_64-unknown-motor`, niveau 3) ; couche `moto-rt` publiée | un **fork** de `rust-lang/rust` pour les correctifs du compilateur natif ; forks de `stacker`, `libc`, `libloading` (« The Rust fork keeps Motor OS-only patches in the main compiler workspace ») | <https://github.com/moturus/motor-os/blob/main/docs/build-rustc.md> |
| Hermit | **amont** (niveau 3) ; `hermit-abi` publiée | aucune `std` hors arbre ; programmes construits avec `build-std` ou chaîne reconstruite | <https://github.com/rust-lang/rust/blob/1.96.0/src/doc/rustc/src/platform-support/hermit.md> |
| Redox | **amont** (`x86_64-unknown-redox` niveau 2) via la variante Unix et `relibc` | fork du compilateur sur leur GitLab (non sourcé ici) | <https://github.com/rust-lang/rust/blob/1.96.0/src/doc/rustc/src/platform-support/redox.md> |

**Conclusion** : il n'existe pas de « `std` hors arbre » au sens propre :
`std` vit dans `library/` de `rust-lang/rust`. Les deux choix réels sont
(a) une série de correctifs sur l'étiquette stable épinglée (ce qu'É4
appelle route B) et (b) l'amont (route C). Le coût de (a) est dominé par
les réorganisations de `sys/` (1.2 : deux refontes en deux ans). Le coût de
(b) : revue amont, crate publiée, mainteneur désigné. Recommandation :
**(a) jusqu'à 4.4 inclus, puis (b) pour la cible et `std`** dès que le
dépôt est public ; le **compilateur natif** (étape 5) restera une série de
correctifs hors amont, comme chez Motor OS (édition de liens statique de
`rustc_driver`, macros en processus). Mesure de suivi : lignes de la série
hors `sys/**/silex.rs`, consignées à chaque jalon (déjà R1 d'É4).

## 3. Héberger `rustc` (et la construction) sur Silex

### 3.1 Dépendances réelles de `rustc`

| Dépendance | Fait | Conséquence pour Silex | Source |
|---|---|---|---|
| LLVM (C++) | facultatif : `rust.codegen-backends` ; **le premier de la liste devient le moteur par défaut** de chaque `rustc` construit ; réglable par cible (`[target.<triple>] codegen-backends`) | `rustc` pour l'hôte `x86_64-unknown-silex` avec `["cranelift"]` : Cranelift par défaut **sans `-Zcodegen-backend`** — point « à vérifier » d'É5 (14) tranché favorablement | `bootstrap.example.toml` @1.96.0 : <https://github.com/rust-lang/rust/blob/1.96.0/bootstrap.example.toml> ; fonction `llvm` de `compiler/rustc/Cargo.toml` |
| « Note that the LLVM codegen backend is special and will always be built and distributed » | même fichier | à vérifier en 5.1 : que le réglage par cible évite LLVM pour l'hôte Silex | idem |
| `librustc_driver` | `crate-type = ["dylib"]` | correctif nécessaire pour un `rustc` statique ; **précédent** : Motor OS n'a « no shared `librustc_driver` » | `compiler/rustc_driver/Cargo.toml` @1.96.0 ; <https://github.com/moturus/motor-os/blob/main/docs/toolchain.md> |
| fichiers projetés | `rustc_data_structures::memmap` : `memmap2` sauf `cfg(any(miri, target_arch = "wasm32"))` → `Vec<u8>` lu | correctif d'une ligne (`target_os = "silex"`) ; `memmap2` lui-même compile vers un `stub.rs` pour tout OS non Unix/Windows | `compiler/rustc_data_structures/src/memmap.rs` @1.96.0 ; `src/lib.rs` de `memmap2-rs` (branche `master`) |
| `stacker` / `psm` | `psm` : `x86_64` hors Windows → `src/arch/x86_64.s` (indépendant de l'OS) ; `stacker` : chemin de repli explicite pour `wasm32`, `hermit`, `motor` | ajouter `silex` à `stacker` (correctif local, Motor a son fork « allocation-based stack guard ») ; **la pile de 256 Mio d'É5 (4) devient inutile** | `psm/build.rs`, `src/lib.rs` de `rust-lang/stacker` ; doc Motor ci-dessus |
| `jobserver` | `cfg(not(any(unix, windows)))` → `wasm.rs` | compile tel quel ; l'« implémentation Silex client seul » d'É5 (4) est déjà le comportement par défaut (à vérifier : sémantique de `wasm.rs`) | `src/lib.rs` de `rust-lang/jobserver-rs` |
| allocateur | `jemalloc` facultatif (fonction) | sans `jemalloc` ; tas de `rt` | `compiler/rustc/Cargo.toml` @1.96.0 |
| archiveur | interne à `rustc` (crate `ar_archive_writer`) | rien (non sourcé) | — |
| éditeur de liens | externe, lancé par `std::process::Command` | `wild` comme processus enfant : héritage de l'espace de noms (Q4) | — |
| sysroot | trouvé depuis `current_exe()` | `current_exe` doit rendre `/toolchain/bin/rustc` (É4 le prévoit si le chemin est dans l'espace de noms) ou `--sysroot` explicite | non sourcé (comportement connu de `rustc_session::filesearch`) |

### 3.2 Moteur Cranelift : état et limites

- Plates-formes : Linux x86-64 « Fully supported and tested » ; « Other
  unixes ❓ » ; aucune mention d'OS non Unix. Source : README de
  `rustc_codegen_cranelift` (branche `main`) :
  <https://github.com/rust-lang/rustc_codegen_cranelift/blob/main/Readme.md>.
- Non pris en charge : SIMD partiel (`std::arch`), **déroulement sur
  panique « experimental … `-Cpanic=abort` is enabled by default »** ;
  ticket ouvert « Support unwinding on panics » (#1567, mis à jour le
  2026-05-15), qui renvoie à l'absence de déroulement dans Cranelift
  (wasmtime #1677). Sources : README ; API GitHub, issue #1567.
- **Assembleur** : `global_asm!` (et l'`asm!` en ligne, abaissé en
  assembleur global) est assemblé **par un processus externe** : soit `as`
  (si `CG_CLIF_FORCE_GNU_AS`), soit **`rustc` lui-même relancé avec
  `-Zcodegen-backend=llvm`**. Sans LLVM sur Silex, seule la voie « `as` »
  reste → `silex-as` est **obligatoire** (point d'É5 tranché) et doit
  accepter le texte que Cranelift génère (directives comprises). Source :
  `src/global_asm.rs` (branche `main`).
- **Fonctions du processeur** : sur x86-64, cg_clif déclare toujours
  `fxsr, sse, sse2, x87` (`src/lib.rs`, `target_features`), alors que
  `x86_64-unknown-none` @1.96.0 a `features: "-mmx,-sse,…,+soft-float"`,
  `rustc_abi: Softfloat`, `disable_redzone: true`, `code_model: Kernel`,
  `stack_probes: Inline`, et `x86_64-unknown-uefi` `"-mmx,-sse,+soft-float"`.
  Sources : `x86_64_unknown_none.rs`, `x86_64_unknown_uefi.rs` @1.96.0 ;
  `src/lib.rs` de cg_clif. **Risque majeur pour 5.6** : un noyau qui
  exécute une instruction SSE sans sauver l'état flottant du fil
  utilisateur corrompt cet état (intégrité, donc sécurité). Sondes de pile
  : cg_clif active `enable_probestack` + `probestack_strategy = "inline"`
  sur certaines cibles (même fichier) : à vérifier pour x86-64 (É5, 7.4).
- Vitesse : construction en mode *debug* de Cranelift lui-même, 29,6 s
  (Cranelift) contre 37,5 s (LLVM), 125 contre 211 secondes de processeur ;
  code produit « environ deux fois plus lent » que LLVM sur certains
  bancs (article de 2020 cité). Source : LWN, « Cranelift code generation
  comes to Rust », mars 2024, <https://lwn.net/Articles/964735/>.
  Les chiffres de É5 (10) sont donc atteignables pour le temps de
  compilation ; la règle « < 10 % de LLVM » d'É5 (7.4) ne sera presque
  certainement pas atteinte (non sourcé pour le code de Silex : à mesurer).

### 3.3 Éditeur de liens

- `wild` : MIT OR Apache-2.0 ; ELF x86-64 sous Linux, plus Mach-O et
  Windows ; version 0.11.0 (2026-10-24) exige `rust-version = "1.99.0"`
  — **incompatible avec la stable épinglée 1.96.0** (dernière version
  compatible à déterminer ; 0.9.0 date du 2026-05-23). Dépendances :
  `libc`, `memmap2`, `libloading`, `jobserver`, `rayon` (via `blake3`),
  `iced-x86`, `gimli`… Sources : README, `Cargo.toml` et API des
  versions de `wild-linker/wild`.
- Scripts : `SECTIONS`, `PHDRS` (🧪 partiel : « `AT` attribute is not yet
  supported »), `. = expr` (🧪 : expressions constantes), `ENTRY`,
  `KEEP`, `ALIGN`, `/DISCARD/` à vérifier. Source :
  <https://github.com/davidlattimore/wild/blob/main/LINKER_SCRIPT_SUPPORT.md>.
  Le `kernel/linker.ld` de Silex n'emploie que `ENTRY`, `PHDRS … FLAGS(n)`,
  `. = constante`, `ALIGN(4096)`, sorties `name 0 :` et `/DISCARD/` :
  **probablement couvert**, à prouver par une construction du noyau par
  `wild` **sur l'hôte** dès 5.1. `--orphan-handling=error` : non listé.
- Portage de `wild` sur Silex : `memmap2` → `stub.rs` (erreurs à
  l'exécution) : correctif « lire dans un tampon » nécessaire ;
  `libloading` (greffons LTO) : fonction à retirer.
- Alternatives : `lld` (C++, donc LLVM et `libc++`) ; `mold` (C++,
  non sourcé) ; éditeur maison : coût élevé, aucun gain sur `wild`.

### 3.4 Macros procédurales et chargement dynamique

- Précédent décisif : **Motor OS n'utilise pas de chargement dynamique**.
  « Motor rustc uses a static PIE executable and exchanges the existing
  private proc-macro bridge messages with it over framed stdin/stdout »
  ; « the Motor executable transport is process separation, not a
  sandbox ». Source : README de Lorry,
  <https://github.com/moturus/motor-os/blob/main/src/bin/lorry/README.md>
  (section « Procedural macros »).
- Sur Silex, la séparation en processus **devient** un bac à sable : le
  processus de la macro ne reçoit que ses deux tuyaux (aucun espace de
  noms) — mieux que le `rt::dl` d'É5 (4), qui exécute la macro dans
  `rustc` avec toutes ses capacités (`/src` en écriture, `/target`).
  Bénéfices secondaires : pas de chargeur ELF dynamique, pas de TLS
  dynamique (`__tls_get_addr`, `R_X86_64_DTPMOD64` qu'exige un `.so`, non
  sourcé), et une macro compilée en `panic=abort` par Cranelift (3.2) qui
  panique tue son processus au lieu de `rustc`. Coût : correctif de
  `rustc` (client du pont `proc_macro` côté `rustc_expand`) ; latence
  d'un aller-retour de tuyau par invocation de macro (à mesurer, 5.3).

### 3.5 `cargo`

- `cargo` 0.103 (branche `master`) dépend **sans option** de `curl`,
  `curl-sys`, `git2`, `git2-curl`, `libgit2-sys`, `gix` ; seule
  `openssl` est facultative. Source :
  <https://github.com/rust-lang/cargo/blob/master/Cargo.toml>.
  Retirer réseau et `git` = réécrire les sources de registre et de `git`
  et leurs appelants : bien au-delà du seuil de 3 000 lignes d'É5 (5.1)
  (estimation non sourcée).
- Précédent : Motor OS — « There is no native Cargo … Lorry is the native
  build driver » (Cargo-compatible : mêmes `Cargo.toml` et `Cargo.lock`,
  binaires identiques, hors ligne). Source :
  <https://github.com/moturus/motor-os/blob/main/docs/toolchain.md>.
- **Recommandation : décider `sbuild` maintenant** (le repli d'É5 devient
  le chemin), avec un raccourci pour 5.4 : l'hôte produit le graphe résolu
  par `cargo metadata --format-version 1 --filter-platform …` (stable),
  `sbuild` le consomme ; la résolution des fonctionnalités dans `sbuild`
  vient en 5.5.

### 3.6 Mémoire, temps, disque

| Grandeur | Chiffre | Source |
|---|---|---|
| construire `rustc` | 8 Go+ de RAM, 30 Go+ de disque, « more than half an hour » | <https://rustc-dev-guide.rust-lang.org/building/prerequisites.html> |
| `rustc` natif + analyseur, Motor OS, 4 vCPU, 8 Gio | cas natif complet 90 s ; mémoire physique de la VM échantillonnée 3 Gio ; un `lorry check` descendant 64 Mio virtuels / 16 fils | <https://github.com/moturus/motor-os/blob/main/docs/build-rustc.md> |
| suite de tests native de Motor OS | 8 Gio par défaut (debug), 4 Gio (release) | idem |
| `rustc` pour une crate moyenne, taille du binaire statique sans LLVM | non sourcé : à mesurer en 5.1 (ordre de grandeur attendu : 100 Mio pour le binaire, centaines de Mio par `rustc`) | — |

La machine de 8 Gio et 8 processeurs d'É5 (4) est cohérente avec Motor OS.

### 3.7 Processus, tuyaux, fichiers

`cargo`/`sbuild` → `rustc` → `wild` / `silex-as` / macros : tout passe par
`std::process::Command`, tuyaux, `current_dir`, environnement — fournis par
É4 (4.4). Pas de `fork`/`exec` nécessaire (non sourcé pour `rustc` ; vrai
pour `std::process` qui abstrait `posix_spawn`/`fork` sur Unix).

## 4. Chemin le plus court vers « Silex compile Silex »

### 4.1 Stratégies

**S1 — Rust pur : `rustc` (construit sur l'hôte) + Cranelift + `wild` +
`silex-as` + `sbuild` + macros en processus.** C'est É5 corrigée par les
précédents de Motor OS.

**S2 — Voie Motor OS : `rustc` + LLVM natifs**, au-dessus d'une `libc`
(relibc en Rust, ou mlibc en C++) et de `libc++`/`libunwind`/`compiler-rt`
de LLVM, `lld` ; `sbuild`.

**S3 — Croisé d'abord, auto-hébergement ensuite** : l'étape 5 livre la
reproductibilité hôte ↔ hôte (Cranelift) et `rustc` sur Silex pour les
seuls programmes d'espace utilisateur ; le noyau et le chargeur restent
construits par l'hôte jusqu'à ce que S1 (ou S2) les couvre.

### 4.2 Comparaison

| Critère | S1 | S2 | S3 |
|---|---|---|---|
| Code tiers importé sur Silex | `rustc` sans LLVM, Cranelift, `wild` (Rust) ; ordre : quelques millions de lignes de Rust (non sourcé) | idem + **LLVM (plusieurs millions de lignes de C++)**, une `libc`, `libc++` (non sourcé) | comme S1, moins le noyau |
| Langages non sûrs | aucun hors `unsafe` Rust | C et C++ | aucun |
| Surface d'attaque | chaîne en espace utilisateur, bac à sable par espace de noms, macros isolées | + analyse C++ d'entrées non fiables (sources) ; `libc` = seconde interface système, contraire à l'anti-objectif « couche POSIX » d'É5 | la plus petite |
| Performance du code produit sur Silex | Cranelift : jusqu'à ~2× plus lent sur certains bancs (LWN 2024) ; versions livrées par LLVM sur l'hôte (É5, 7.4) | identique à l'hôte (LLVM) ; versions livrées **pourraient** être construites sur Silex | identique à S1 |
| Vitesse de compilation | meilleure (−40 % de temps processeur, LWN 2024) | moindre | — |
| Reproductibilité hôte ↔ Silex | Cranelift contre Cranelift (É5, 7.3) | **LLVM contre LLVM : les versions livrées elles-mêmes** | partielle |
| Noyau `x86_64-unknown-none` | **risque : SSE et flottants logiciels** (3.2) | aucun (LLVM respecte `-sse`) | évité |
| Effort (ordre, non sourcé) | moyen : correctifs `rustc` (statique, `memmap`, `stacker`, macros), `silex-as`, `sbuild` | très élevé : porter une `libc`, `libc++`, LLVM, `lld` ; Motor y a passé plusieurs années | faible |
| Prouvé par un tiers | non (pièces séparément) | **oui** (Motor OS) | — |
| Respect des non-objectifs d'É4/É5 | oui | **non** (« `libc` : aucune » ; « LLVM sur Silex ») | oui |

### 4.3 Recommandation : S1, avec trois ajustements et un point de décision

1. **Macros en processus** (3.4) au lieu de `rt::dl` : supprime un chargeur
   dynamique, rend la macro inoffensive (aucune capacité), absorbe
   `panic=abort`.
2. **`sbuild` d'emblée** (3.5) ; `cargo` n'est plus un objectif.
3. **Noyau compilé par Cranelift sous contrôle** : `xtask` refuse un noyau
   dont le texte contient une instruction MMX/SSE/AVX (désassemblage par
   `iced-x86`, déjà dépendance prévue) ; essai sur l'hôte **dès 5.1** ; si
   cg_clif émet du SSE dans le noyau, correctif de cg_clif (fonctions
   cibles respectées) **ou** décision : noyau et chargeur construits par
   l'hôte, preuve d'autonomie limitée à l'espace utilisateur (S3) — à
   soumettre au propriétaire.
4. **Point de décision 5.1** : si le `rustc` statique sans LLVM n'est pas
   obtenu en moins de N jours de travail (à fixer), on ne bascule pas vers
   S2 (contraire aux non-objectifs) mais vers l'ordre B du README de Silex (2.3).

**Coût si l'on se trompe** : (a) si Cranelift ne sait pas construire un
noyau sûr, on perd « Silex construit son noyau » (reste : espace
utilisateur, S3) — la preuve d'autonomie est diminuée, pas la sécurité ;
(b) si le correctif de `rustc` (statique, macros) devient trop gros pour
être suivi, chaque mise à jour de Rust coûte des jours (Motor le paie) ;
(c) si la performance de Cranelift est trop basse pour développer le bureau
sur Silex (R6 d'É5), on garde la compilation croisée (mêmes sources) —
aucun code perdu. Dans tous les cas, `std` (étape 4) reste entièrement
utile.

## 5. Ce que cela impose aux étapes antérieures

Résumé (détail et jalons dans [`exigences-amont.md`](../exigences-amont.md)) :

| Besoin | Constat dans le dépôt | Gravité |
|---|---|---|
| projections de plusieurs Gio par processus | `MAX_MAPPINGS = 4096` (`lib/uspace`), `MAX_MAP_PAGES = 512` et « un enregistrement de projection par tranche de 2 Mio » (conception d'ensemble, 6.3) → **8 Gio au plus**, moins la fragmentation | haute |
| image de 100 Mio lancée des centaines de fois | `silex-spawn` copie chaque segment dans une `Memory` neuve (É3, 5) | haute (performance) |
| `PT_TLS` dans les exécutables | refusé par `lib/elf/src/pie/mod.rs` | haute (bloquant 4.1) |
| héritage de l'espace de noms par `Command` | `std` ne passe que `/config /cache /data` (É4, 4) ; `rustc` lance `wild` sans le savoir | haute (bloquant 5.2) |
| renommage qui remplace une cible existante, dates en ns | `rename` d'É3 (9.2) muet sur le remplacement | moyenne |
| quotas débités à la création | décision 12 de la conception d'ensemble : 256 Mio de pile = 256 Mio de quota | moyenne (résolue par `stacker`) |
| `fork`/`exec`, `mmap` de fichiers, grandes pages pour l'utilisateur | **non nécessaires** (repli `Vec`, `spawn`) | — |
| horloge 10 ms | suffit (dates de fichiers en ns par `clock_now`) | basse |
| entropie | `RDRAND` en mode utilisateur suffit à `HashMap` ; aucune crypto dans la chaîne | basse |
