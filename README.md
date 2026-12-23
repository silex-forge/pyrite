# Pyrite

Pyrite est le **compilateur Rust du système d'exploitation Silex** : la
chaîne de compilation qui, à terme, tournera sur Silex même — `rustc`
avec le générateur de code Cranelift, un éditeur de liens, un assembleur,
un outil de construction et le portage de la bibliothèque standard de
Rust. Son but : que **Silex compile Silex**.

La pyrite est le minerai de fer qui fait jaillir l'étincelle quand on la
frappe contre le silex. Et Rust, c'est la rouille du fer.

**État : 0.20.1 — des cadres de pile partagés, une porte de la chaîne qui reprend.** Un programme Rust
ordinaire (`println!`, `Vec`, `String`, `std::fs::read_to_string`,
`read_dir`, `Instant`, `sleep`, `thread::spawn`, `thread_local!`,
`Mutex`, `Condvar`, `RwLock`, `Once`, canaux, `catch_unwind`,
`env::args`, `env::var`, `current_dir`, `process::Command` avec
`Stdio::piped()`) se construit sur l'hôte pour Silex et tourne sous QEMU
dans une image de Basalte, avec et sans KVM, sur 1 ou 4 cœurs. Cette
`std` écrit sur le journal du noyau, alloue, mesure le temps, dort,
**lit et écrit** les fichiers du service de fichiers d'Ardoise qu'on lui
donne (créer, écrire, renommer, copier, supprimer, dossiers),
crée des fils (pile avec page de garde, variables locales natives)
qu'elle synchronise sur les futex du noyau, déroule la pile sur une
panique quand le programme est construit avec `panic = unwind`, dit
quel fil a débordé de sa pile, et lance d'autres programmes : arguments,
environnement, dossier, tuyaux dans les deux sens, code de sortie, faute
de l'enfant, à qui il transmet son journal et ses fichiers quand le
manifeste le permet (`+give`). `cargo test` d'une crate tourne sous
Silex (`scripts/std.sh <crate> --test`), avec les mêmes issues que sur
l'hôte, aux écarts écrits près (`essais/exclusions.txt`) : les essais
de `core` (2 446), d'`alloc` (1 660), les essais d'intégration de `std`
(459), ceux de `memchr`, `hashbrown`, `regex`, `regex-syntax`,
`serde_json`, `smallvec`, `either`, `fnv` et de Pyrite, avec KVM sur 1
et 4 cœurs et sans KVM, quatre machines QEMU à la fois. Chaque processus
a un espace de noms (préfixe → service de fichiers) qu'il transmet à ses
enfants et qu'il peut étendre (`CommandExt::mount`). Le réseau n'est pas
encore pris en charge (liste dans la
[conception](docs/design/etape-4-bibliotheque-standard.md), 9.2).

Depuis 0.7.0, **la chaîne de Pyrite** : Rust 1.96.0 reconstruit sur
l'hôte par `x.py` depuis l'archive de sources officielle, avec la cible
`x86_64-unknown-silex` intégrée au compilateur, la `std` de Silex,
`cargo` et `rust-lld` (`scripts/chaine.sh`, liée à rustup sous le nom
`pyrite`). Avec elle, `cargo +pyrite build --target
x86_64-unknown-silex` construit un programme pour Silex **sans
`RUSTC_BOOTSTRAP`** ni `-Zbuild-std`, `std::os::silex` compris ;
exemples, scénarios et essais Rust passent avec elle comme avec la voie
légère, et les essais unitaires de `std` tournent sous Silex (`x.py
test`). Une construction complète prend environ 22 min sur 12 cœurs et
13 Gio de disque.

Depuis 0.8.0, **`rustc` tourne sur Silex** : `scripts/chaine.sh --rustc`
construit avec la chaîne un `rustc` pour `x86_64-unknown-silex`, un seul
exécutable statique de 79 Mio, Cranelift lié dedans, sans LLVM. Sous
QEMU, avec et sans KVM, il répond à `rustc -vV` (hôte
`x86_64-unknown-silex`, version de Cranelift) et à `--print cfg`, et lit
un fichier source au service d'Ardoise, l'analyse et rend son
diagnostic.

Depuis 0.10.0, **`rustc` compile sous Silex** : un programme `std`
(`exemples/compilation`) écrit `/bonjour.rs` sur le volume d'Ardoise
(écriture depuis 0.9.0), lance `/toolchain/bin/rustc` par
`std::process::Command`, et `rustc` en fait l'objet `/bonjour.o` (ELF
relocatable x86-64) en 33 à 37 s avec KVM, 169 à 185 s sans. `/toolchain` est un
volume Ardoise fabriqué sur l'hôte (`scripts/toolchain-image.sh` :
`rustc` et la `std` de la cible) que sert en lecture seule
`pyrite-toolchaind`, monté dans l'espace de noms du programme.

Depuis 0.11.0, **le premier « bonjour » compilé, lié et lancé sous
Silex** : `rustc -C linker=/toolchain/bin/wild -o /bonjour /bonjour.rs`
lance à son tour l'éditeur de liens `wild` (`toolchain/wild` : la crate
`libwild` avec un système de fichiers `std::fs`), qui écrit l'exécutable
sur le volume d'Ardoise ; `std::process::Command::new("/bonjour")` le
lance et il écrit `bonjour`. Compiler et lier prend 38 à 40 s avec KVM, 194 à 198 s sans : lire
`rustc` et la `std` de la cible au service de la chaîne en prend
l'essentiel (mesure dans les [exigences amont](docs/exigences-amont.md),
A1).

Depuis 0.12.0, **les macros procédurales sous Silex** : une crate
`proc-macro` compilée sous Silex est un exécutable que `rustc` lance pour
dérouler ses macros, le pont de `proc_macro` passant par ses tuyaux
(Silex ne charge pas de bibliothèque dynamique). Une dérivation maison
avec attribut d'aide (édition 2021), compilée sous Silex, est dérivée
par une crate compilée sous Silex (édition 2024), qui s'exécute ; une
macro qui panique est rapportée par `rustc`, qui ne meurt pas. Le code
compilé sous Silex déroule la pile sur une panique (Cranelift avec son
dérouleur).

Depuis 0.13.0, **la macro sans rien de `rustc`** : ni fichiers, ni
journal, ni espace de noms, seulement ses tuyaux, avec une échéance
(`SILEX_PROC_MACRO_DEADLINE`, 600 s par défaut) au-delà de laquelle
`rustc` la tue et le dit ; ce qu'elle écrit sur sa sortie standard va
sur sa sortie d'erreur sans troubler le pont. Et **`asm!` et
`global_asm!` sous Silex** : `silex-as` (`toolchain/silex-as`), assembleur
écrit en Rust sur l'encodeur d'`iced-x86`, identique à GNU as sur
l'assembleur de Basalte, que `rustc` lance depuis `/toolchain/bin`.
Pas encore : l'éditeur `edit` (il attend le terminal), le trampoline 16
bits de démarrage des cœurs (`.code16`).

Depuis 0.14.0, **`sbuild`** (`toolchain/sbuild`), le pilote de
construction qui remplacera `cargo` sous Silex : il lit le plan de
`cargo metadata` fait sur l'hôte, les `Cargo.toml` et
`.cargo/config.toml`, résout les fonctionnalités et lance `rustc` avec
les mêmes arguments que `cargo build -v` — vérifié sur les 24
bibliothèques `no_std` de Basalte — et ne refait que ce dont le contenu
a changé. Depuis 0.15.0, il tourne aussi sous Silex : lancé dans une
copie de l'espace de travail de Basalte, il y construit pour
`x86_64-unknown-none` `basalte-frame-alloc` et `basalte-cap` avec leurs
dépendances (douze bibliothèques, 493 s avec KVM, 40 min sans) par le `rustc` de
Silex, et chaque `.rlib` est identique à l'octet à celle que le `rustc`
de l'hôte avec le même moteur (`toolchain/rustc-hote`) fait sur l'hôte
(scénario `kernel-crate-on-silex`). Depuis 0.16.0, il compile et lance
les scripts de construction (`build.rs`, avec l'environnement et les
instructions de cargo, l'hôte résolu à part), construit plusieurs unités
à la fois (`-j`, borné par la mémoire : une unité qui ne tient pas est
refusée avant tout lancement), prend un verrou sur son dossier de
construction et lit les sources copiées par `cargo vendor` ; sous Silex,
chaque script tourne dans un bac à sable — l'espace de travail en
lecture seule, son `OUT_DIR` en écriture, rien d'autre (scénario
`sbuild-build`). Depuis 0.17.0, `sbuild` fait son plan lui-même à partir
de `Cargo.toml` et `Cargo.lock` (le même que celui de `cargo metadata`)
et `sbuild test` construit et lance les essais ; sous Silex, sans rien de
l'hôte, il construit et lance ceux de `basalte-frame-alloc` et
`basalte-cap` dans un volume de travail de 64 Mio, `/work` (scénario
`kernel-tests-on-silex`). `sbuild` compte sa propre mémoire et ne lance
que les unités que son quota porte encore, et le dit (`Jobs reduced to
N`). Depuis 0.18.0, Silex construit son noyau : sous Silex, `sbuild`
construit le noyau Basalte entier, `wild` le lie selon son `linker.ld`
(PHDRS, `--orphan-handling=error`), et ce noyau démarre à la place de
celui de l'hôte (scénario `kernel-on-silex`). Depuis 0.19.0, ce noyau est identique à l'octet
au même noyau construit sur l'hôte par la même chaîne, sur 1 ou 4 cœurs
(`repro`, `repro-smp`), et `check-codegen` prouve qu'il n'écrit pas
l'état étendu d'un fil (SSE, x87…) ni sous `rsp` ; comparé au noyau de
LLVM (`llvm-vs-clif`), il est deux fois plus gros et ses cadres de pile
quatre fois : les versions livrées restent construites par LLVM. Depuis
0.19.1 (Basalte 0.27.0, piles des cœurs avec marge et garde), il démarre
aussi sur 4 cœurs. Depuis 0.20.0, Cranelift partage les emplacements de
pile des variables dont le stockage n'est jamais vivant au même moment
(R9) : les cadres du noyau baissent d'un quart.

**Limite connue (0.20.0)** : sur 4 cœurs, un programme dont les fils
allouent beaucoup est plus lent que sur un seul. Le tas de processus de
Basalte n'a qu'un verrou, et ses attendants passent par des appels système
qui prennent le verrou global du noyau. `scripts/passage-echelle.sh` le
mesure sous KVM (`exemples/tas-concurrent`, 4 fils, même travail sur 1 et
4 cœurs), lancé et affiché par la porte sans la bloquer :

| tas | 1 cœur | 4 cœurs | rapport |
|---|---|---|---|
| Basalte 0.29.0 (`thread_yield` en boucle, épinglée) | 240 ms | 471 ms | 1,96 |
| Basalte 0.33.1 (futex, non adoptée) | 346 ms | 1 855 ms | 5,36 |
| attente active seule (essai) | 497 ms | 2 846 ms | 5,73 |
| glibc sur l'hôte (arènes par fil) | 260 ms | 160 ms | 0,62 |

Le contrôle exige un rapport d'au plus 1 ; il reste affiché et non
bloquant tant que Basalte 0.34.0 (caches par fil) n'est pas adoptée :
Pyrite 0.20.0 garde Basalte 0.29.0. Dans la CI seule, memchr sur 4 cœurs
sans KVM a 1 500 s au lieu de 600 (`PYRITE_DELAI_MEMCHR_SMP4` dans
`ci.yml`, vérifié par `scripts/delais.sh`), à remettre à 600 avec les
caches par fil.

## Construire et essayer

Prérequis : la chaîne Rust épinglée (`rust-toolchain.toml`, avec
`rust-src` et la cible `x86_64-unknown-none`), la *nightly* de Miri (`nightly-2026-12-06`, composant
`miri`), `qemu-system-x86_64`, OVMF, `readelf`, et les dépôts frères
`basalte`, `galet`, `ardoise` et `quartz` à côté de celui-ci (sinon
leurs dépôts publics) ;
`pyrite-banc` prend `gres-banc` au SHA de Grès déclaré dans
`dependances.toml` (accès réseau à la première construction), que la porte
relit par `gres-dependances verifier` de Grès (`scripts/dependances.sh`). L'intégration continue
(`.github/workflows/ci.yml`) joue la porte complète sans KVM
(`scripts/porte.sh`), et elle seule. Elle ne construit pas la chaîne de
Pyrite et ne lance donc aucun scénario de la porte de la chaîne
(`rustc-silex`, `kernel-crate-on-silex`, `sbuild-build`,
`kernel-tests-on-silex`, `kernel-on-silex`) : ceux-là ne sont prouvés
que par `scripts/porte-chaine.sh`, en local, avec et sans KVM
(`kernel-on-silex` sans KVM dure plus de trois heures, au-delà de ce
que permet un job de la CI). Pour le noyau, la CI prouve sur l'hôte que
`wild` lie selon un script PHDRS comme GNU ld (`toolchain/wild/tests/phdrs.rs`)
et que `sbuild` lance les mêmes commandes que cargo sur `basalte-kernel` ;
elle ne prouve ni la construction sous Silex ni le démarrage du noyau
ainsi construit. La chaîne
de Pyrite demande en plus `cmake`, `ninja`, un compilateur C++ et
`python3` (construction de LLVM), et l'accès à static.rust-lang.org
(archive de sources, compilateur d'amorçage).

| Commande | Effet |
|---|---|
| `scripts/basalte.sh [--build]` | copie de Basalte à la révision de `basalte.rev` sous `target/`, avec les correctifs provisoires de `toolchain/amont/` s'il y en a (copie seulement ; aucun depuis 0.5.1) ; avec `--build`, son chargeur et ses outils |
| `scripts/ardoise.sh [--build]` | copie d'Ardoise à la révision de `ardoise.rev` sous `target/` (dont `ardoise-proto`, que prend `std::fs`) ; avec `--build`, son service de fichiers `ardoised` |
| `scripts/std.sh [exemples/<programme>]` | `core`, `alloc`, `std` corrigées (`toolchain/patches/`) et le programme, pour la cible |
| `scripts/std.sh <crate> --test [arguments…]` | `cargo test` de la crate pour la cible, chaque exécutable d'essai lancé sous Silex par `scripts/silex-run.sh` |
| `scripts/silex-run.sh <exécutable> [arguments…]` | lance un exécutable de la cible sous QEMU (le `runner` de Cargo) et rend son code ; `PYRITE_SANS_KVM=1`, `PYRITE_SMP` |
| `scripts/essais.sh <crate> [--sans-kvm] [--smp <cœurs>]` | `cargo test` sur l'hôte puis sous Silex, listes comparées essai par essai, écarts de `essais/exclusions.txt` retirés |
| `scripts/essais-tous.sh [--jobs <n>] [kvm] [tcg] [kvm-smp4] [tcg-smp4]` | `essais.sh` sur toutes les crates, `n` machines QEMU à la fois |
| `scripts/crates.sh` | pose sous `target/crates` les crates ordinaires de `essais/crates.txt`, sommes vérifiées, et leurs dépendances corrigées pour Silex (`essais/crates-corrigees.txt`, `toolchain/crates/`) |
| `scripts/bibliotheque.sh` | pose sous `target/bibliotheque` `coretests`, `alloctests` et les essais d'intégration de `std`, pris dans `rust-src` |
| `scripts/cible.sh` | compare la spécification de la cible lue par `rustc` au fichier attendu |
| `scripts/scenario.sh <scénario> [--sans-kvm] [--smp <n>]` | image de Basalte avec le programme (`std-hello`, `std-panique`, `std-fs`, `std-fils`, `std-pile`, `std-unwind`, `std-process`, `std-process-relais`), démarrée sous QEMU sur n cœurs et journal jugé par `pyrite-banc` (banc commun `gres-banc` de Grès) |
| `scripts/porte.sh` | porte de qualité complète (format, clippy, essais, Miri, cible, scénarios et essais Rust sous Silex avec et sans KVM) |
| `scripts/chaine.sh [--pose \| --rustc \| --essais]` | la chaîne de Pyrite : archive de sources 1.96.0 vérifiée et corrigée sous `target/chaine`, `x.py build` de `library` (hôte et Silex) et de `cargo`, liée à rustup sous le nom `pyrite` ; avec `--rustc`, `rustc` pour Silex (Cranelift, statique) dans `target/chaine/rustc-silex/bin/rustc` ; avec `--essais`, `x.py test library/std` sous Silex |
| `scripts/scenario-rustc.sh [--sans-kvm]` | scénario `rustc-silex` : le `rustc` pour Silex sous QEMU (`-vV`, `--print cfg`, analyse d'un fichier lu au service d'Ardoise), puis `exemples/compilation` qui écrit `/bonjour.rs`, le fait compiler et lier par `/toolchain/bin/rustc` et `/toolchain/bin/wild`, et lance `/bonjour` ; puis une macro procédurale maison et la crate qui la dérive, les macros qui paniquent, bouclent, lisent des fichiers ou bavardent, et une crate avec `asm!` et `global_asm!` assemblés par `/toolchain/bin/silex-as` |
| `scripts/scenario-noyau.sh [--sans-kvm]` | scénario `kernel-crate-on-silex` : `exemples/noyau` lance `/toolchain/bin/sbuild` sous Silex, qui construit `basalte-frame-alloc` et `basalte-cap` (douze bibliothèques pour `x86_64-unknown-none`) ; chaque `.rlib` comparée à l'octet à celle du `rustc` de l'hôte avec Cranelift (`target/chaine/rustc-hote`), puis une seconde passe qui ne refait rien |
| `scripts/scenario-essais-noyau.sh [--sans-kvm]` | scénario `kernel-tests-on-silex` : `exemples/essais-noyau` lance `sbuild plan --native` puis `sbuild test --release -p basalte-frame-alloc -p basalte-cap` sous Silex sur Basalte entier (sources seules), dans `/work` ; essais passés |
| `scripts/scenario-noyau-entier.sh [--sans-kvm] [--smp <n>]` | scénario `kernel-on-silex` : `exemples/noyau-entier` lance `/toolchain/bin/sbuild build --release -p basalte-kernel` sous Silex (Cranelift, `silex-as`, `wild` avec `linker.ld`), recopie le noyau au journal ; l'hôte le reconstitue, vérifie entrée et segments, `check-codegen`, le compare au noyau construit sur l'hôte par la même chaîne (`repro-diff`, identique attendu) et le démarre (`PYRITE_NOYAU`) ; `--smp <n>` construit sur n cœurs, deux unités à la fois (`repro-smp`), puis démarre le noyau sur n cœurs (la porte de la chaîne lance `--smp 4` avec KVM) |
| `scripts/scenario-scripts.sh [--sans-kvm]` | scénario `sbuild-build` : `exemples/scripts` lance `/toolchain/bin/sbuild` sous Silex sur l'espace d'essai des scripts de construction : refus `quota.memory` sans rien lancer, `-j 4` ramené par la mémoire, sept unités dont deux `build.rs` lancés dans leur bac à sable (vu de l'intérieur), `.rlib` identiques à celles de l'hôte, seconde passe sans rien |
| `scripts/llvm-contre-clif.sh <noyau>` | `llvm-vs-clif` : le noyau de LLVM contre celui de Cranelift (tailles, cadres de pile, démarrage jusqu'à `init` avec KVM, `check-codegen`) et la décision mécanique de la conception (7.4) |
| `scripts/toolchain-image.sh` | volume Ardoise de la chaîne sous Silex (`target/chaine/toolchain.img`) : `toolchain/bin/rustc`, `toolchain/bin/wild` et `toolchain/bin/silex-as` (construits ici) et la `std` de la cible, servi en lecture seule par `pyrite-toolchaind` (`services/`) ; `PYRITE_TOOLCHAIN=1 scripts/silex-run.sh …` le monte sous `/toolchain` |
| `PYRITE_CHAINE=1 scripts/std.sh …` | la même chose que `scripts/std.sh`, par la chaîne de Pyrite (`cargo +pyrite`, cible intégrée, sans `RUSTC_BOOTSTRAP`) ; vaut aussi pour `scenario.sh`, `essais.sh`, `essais-tous.sh`, `cible.sh` |
| `scripts/porte-chaine.sh` | porte de la chaîne (locale) : chaîne à jour, cible intégrée, exemples, scénarios avec et sans KVM, essais Rust et essais de `std` par `x.py`, avec la chaîne ; `rustc` pour Silex (statique, sans LLVM, scénario `rustc-silex` avec et sans KVM) ; reprise après une coupure (étapes vertes sautées pour le même arbre et la même chaîne, `--tout` rejoue tout) |

Organisation : `toolchain/` (spécification de la cible, série de
correctifs de `library/`, correctifs du compilateur dans
`toolchain/compilateur/`, `bootstrap.toml` de la chaîne, programme d'entrée de `rustc` pour Silex dans `toolchain/rustc-silex/`), `crates/silex-rt-std`
(ce que `std` prend à Silex : départ, journal, tas, sortie, horloges,
fichiers, fils, attentes, relais de faute, lancement, tuyaux),
`crates/pyrite-banc` (banc des scénarios QEMU, outil de l'hôte), `toolchain/controle` (contrôles des binaires : `check-codegen`, `repro-diff`, `cadres`), `exemples/`
(programmes pour la cible), `essais/` (manifestes d'`init` des
scénarios), `scripts/`.

## Place dans Silex

Silex est un système d'exploitation écrit en Rust, à micro-noyau à
capacités. Il est découpé en projets à noms de pierres :

| Projet | Rôle |
|---|---|
| **Silex** | le système (dépôt `silex-forge/silex`) : services, pilotes, fichiers, terminal, bureau, outillage `xtask` |
| **Basalte** | le noyau : mémoire, ordonnancement, messages, capacités |
| **Jaspe** | la boîte à outils graphique |
| **Pyrite** | le compilateur : bibliothèque standard, `rustc`, éditeur de liens, assembleur, outil de construction |

L'ordre de construction du système est : noyau → pilotes → fichiers et
terminal → **bibliothèque standard** (étape 4) → **compilateur** (étape 5,
« Silex compile Silex ») → bureau → réseau. Pyrite couvre les étapes 4
et 5. Il dépend de ce que Basalte et les étapes 2 et 3 de Silex doivent
fournir, listé avec le jalon où l'ajouter dans
[`docs/exigences-amont.md`](docs/exigences-amont.md).

## Stratégie

Décidée le 2026-12-09, après l'[étude de faisabilité](docs/etude/faisabilite.md) :

- **`rustc` construit sur l'hôte** pour la cible `x86_64-unknown-silex`,
  **lié statiquement** (un seul binaire), avec **Cranelift** pour seul
  générateur de code : ni LLVM ni C++ sur Silex.
- **Éditeur de liens `wild`**, écrit en Rust (MIT OR Apache-2.0).
- **Assembleur maison** (`silex-as`, depuis 0.13.0), syntaxe Intel de GNU
  as réduite à ce que le projet écrit, le reste refusé.
- **Macros procédurales** : chacune est un exécutable lancé dans un
  **processus séparé, sans aucune capacité** ; elle ne parle à `rustc`
  que par deux tuyaux. Aucun chargement dynamique.
- **Outil de construction maison** (`sbuild`), qui lit `Cargo.toml` et
  `Cargo.lock`, plutôt que `cargo` (qui dépend sans option de `curl`,
  `libgit2` et `gix`).
- **Bibliothèque standard** posée sur `rt`, la bibliothèque d'exécution de
  Silex, sans `libc` ; chaîne reconstruite depuis la version **stable**
  épinglée de Rust et une série de correctifs versionnée.

**Écartée** : la voie « LLVM natif » (LLVM, une `libc` et `libc++` portés
sur Silex). Elle a fait ses preuves ailleurs (Motor OS), mais importe une
`libc` et plusieurs millions de lignes de C++ ; ce n'est pas un repli.

**Coût accepté** : le code produit sur Silex par Cranelift est moins
optimisé (les versions livrées restent construites sur l'hôte avec LLVM) ;
`panic = unwind` est expérimental pour ce que Cranelift compile ; et le
noyau construit par Cranelift passe un contrôle par désassemblage qui
refuse toute instruction touchant un registre XMM.

## Feuille de route

Les versions de Pyrite suivent les jalons : 0.1.0 est la conception, le
jalon 4.N livre 0.(1+N).0, le jalon 5.N livre 0.(6+N).0. Le jalon 4.1 est livré en voie légère
(0.2.0, puis 0.2.1 : horloges et `sleep`, Basalte 0.11.0 épinglé) ; A3
et A8, fournies par Basalte 0.11.0
([`docs/exigences-amont.md`](docs/exigences-amont.md)), ont ouvert les
fils et `thread_local!` natif du jalon 4.3 (0.4.0). Basalte 0.12.0 a
apporté le bloc de lancement, le chargeur `spawn`, le relais de faute
(A19) et le compte des cœurs (A18) du jalon 4.4 (0.5.0). Basalte 0.15.0,
épinglé depuis 0.7.1, lit l'horloge sans appel au noyau (A24) et
accorde au lanceur d'essais un journal de 8 Kio/s (A23). Basalte 0.17.2,
épinglé en 0.18.0, construit `Kernel` en place et donne à sa pile de
démarrage une marge et une page de garde : le noyau construit par
Cranelift démarre. Basalte 0.27.0, épinglé en 0.19.1, en fait autant
pour la pile de chaque autre cœur (A27) : ce noyau démarre sur 4 cœurs.
Basalte 0.29.0, épinglé depuis 0.19.2, refuse toute projection à la fois
inscriptible et exécutable (W^X, corrigé en 0.28.0) : `conformes.sh` et
la porte de la chaîne refusent tout exécutable de Silex qui porterait un
tel segment.

| Jalon | Version | Contenu |
|---|---|---|
| [4.1](docs/plans/etape-4-1-cible-std-minimale.md) | 0.2.0 | cible `x86_64-unknown-silex`, `std` minimale (livré, voie légère) |
| [4.2](docs/plans/etape-4-2-fichiers-environnement-temps.md) | 0.3.0, 0.9.0 | fichiers, environnement, temps (livré : temps, fichiers en lecture en 0.3.0, environnement en 0.5.0, écriture en 0.9.0) |
| [4.3](docs/plans/etape-4-3-fils-synchronisation-deroulement-alea.md) | 0.4.0 | fils, synchronisation, déroulement, aléa (livré ; débordement de pile dit et `available_parallelism` depuis 0.5.0) |
| [4.4](docs/plans/etape-4-4-processus-tuyaux-os-silex.md) | 0.5.0 | processus, tuyaux, `std::os::silex` (livré ; journal et fichiers transmis à l'enfant depuis 0.5.1 ; espace de noms depuis 0.10.0) |
| [4.5](docs/plans/etape-4-5-tests-crates-ordinaires.md) | 0.6.0, 0.6.1 | exécuteur de tests, tests de `std`, crates ordinaires (livré : `coretests`, `alloctests`, essais d'intégration de `std`, `memchr`, `hashbrown`, `regex`, `serde_json`… ; essais unitaires de `std` avec `x.py` depuis 0.7.0) |
| [5.1](docs/plans/etape-5-1-rustc-construit-sur-l-hote.md) | 0.7.0, 0.8.0, 0.10.0, suite | `rustc` pour Silex construit sur l'hôte ; décisions mesurées (0.7.0 : la chaîne croisée par `x.py`, livré ; 0.8.0 : `rustc` statique avec Cranelift qui tourne sur Silex, livré ; 0.10.0 : `rustc` compile en objet sous Silex, `/toolchain` monté, livré ; 0.11.0 : `wild` lie sous Silex les programmes de l'espace utilisateur, livré ; `wild` pour le noyau, `silex-pe`, rapport à suivre) |
| [5.2](docs/plans/etape-5-2-hello-world-sur-silex.md) | 0.11.0 | « hello world » compilé sur Silex (livré : `bonjour` compilé, lié et lancé sous Silex ; fermé en 0.11.2, reproductibilité et essais `tests/ui` reportés à 5.7 et 5.6) |
| [5.3](docs/plans/etape-5-3-macros-assembleur-edit.md) | 0.12.0, 0.13.0, suite | macros procédurales en processus (livré en 0.12.0), macro sans capacité et assembleur `silex-as` (livrés en 0.13.0), éditeur `edit` (attend le terminal) |
| [5.4](docs/plans/etape-5-4-sbuild-premier-crate-du-noyau.md) | 0.14.0, suite | `sbuild` sur l'hôte (livré en 0.14.0) ; premier crate `no_std` du noyau construit sur Silex (livré en 0.15.0) ; `build.rs`, `-j`, verrou (0.16.0) |
| [5.5](docs/plans/etape-5-5-xtask-espace-utilisateur.md) | 0.11.0 | `xtask` sur Silex ; tout l'espace utilisateur |
| [5.6](docs/plans/etape-5-6-silex-construit-silex.md) | 0.18.0, suite | le noyau et le chargeur : Silex construit Silex (noyau construit, lié par `wild` et démarré en 0.18.0) |
| [5.7](docs/plans/etape-5-7-reproductibilite-llvm-cranelift.md) | 0.19.0, suite | image de preuve identique au bit près ; LLVM contre Cranelift (noyau reproductible, `check-codegen` et `llvm-vs-clif` en 0.19.0 ; chargeur et arborescence après 5.6) |
| R9 | 0.20.0, suite | emplacements de pile partagés selon le stockage vivant du MIR (correctif 0007, 0.20.0 : cadres du noyau −24 %, `objects::init` −42 %, pile employée sur un cœur secondaire −46 %) ; restent les copies évitées (conception 11.13) |

Règles communes des plans :
[étape 4](docs/plans/etape-4-0-regles-communes.md),
[étape 5](docs/plans/etape-5-0-regles-communes.md).

## Documentation

- Conceptions : [étape 4, bibliothèque standard](docs/design/etape-4-bibliotheque-standard.md),
  [étape 5, compilateur](docs/design/etape-5-compilateur.md).
- [Questions ouvertes](docs/design/questions-ouvertes.md), chacune avec
  sa recommandation (et celles déjà tranchées).
- [Étude de faisabilité sourcée](docs/etude/faisabilite.md).
- [Exigences amont](docs/exigences-amont.md) envers Basalte et Silex.
- [Plans des jalons](docs/plans/).
- [Journal des versions](CHANGELOG.md).

## Licence

Double licence, au choix : [MIT](LICENSE-MIT) ou
[Apache-2.0](LICENSE-APACHE). Voir aussi [`NOTICE`](NOTICE).
