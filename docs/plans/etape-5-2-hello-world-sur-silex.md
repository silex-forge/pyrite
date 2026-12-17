# Jalon 5.2 — « hello world » compilé sur Silex (0.8.0)

Plan du jalon 5.2 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : `rustc` + Cranelift + `wild` produisent sur Silex un
exécutable Silex qui tourne ; la chaîne passe l'espace de noms à ses
enfants selon la règle Q4.

**Prérequis amont** : A1 (images partagées en lecture seule, sans quoi
chaque `rustc` copie ~100 Mio), A4 (héritage d'espace de noms), 4.5 livré.

**État (0.11.0)** : livré sans A1 — `rustc -C linker=/toolchain/bin/wild`
compile et lie `/bonjour.rs` sous Silex, `/bonjour` lancé par
`std::process::Command` écrit `bonjour` (scénario `rustc-silex`, avec et
sans KVM : 38 à 39 s et 194 s, chaque `rustc` lisant ses 80 Mio et les `rmeta`
faute d'A1). `wild` hérite de `rustc` l'espace de noms (`/toolchain` et
la racine). Conception de l'étape 5, 11.4.

**Jalon fermé (0.11.2)** — bilan, preuve par preuve :

| Preuve | État |
|---|---|
| `hello-on-silex` | **livrée** en 0.11.0, sous une autre forme : pas de shell dans Pyrite, c'est `exemples/compilation` (scénario `rustc-silex`) qui lance `rustc` puis `/bonjour` ; le message est `bonjour`. **Cible de temps non tenue** : 38 à 40 s avec KVM au lieu de < 1 s ; la lecture des fichiers de la chaîne par messages de 256 octets en prend l'essentiel (mesure dans [`exigences-amont.md`](../exigences-amont.md), A1) |
| `hello-repro` | **reportée au jalon 5.7** (reproductibilité) : il faut sur l'hôte un `rustc` avec Cranelift pour Silex aux mêmes options ; la chaîne de l'hôte ne construit que LLVM |
| `rustc-ui-smoke` | **reportée au jalon 5.6** (Silex construit Silex), où la suite `tests/ui` tournera par `x.py` sous Silex |
| `rustc-quota` | **reportée au shell** (message localisé) ; le quota est déjà réglable (`CommandExt::quota`, `SILEX_CHILD_QUOTA` depuis 0.11.0) |

Tâches : 1 (`/toolchain`, volume Ardoise en lecture seule, 189 Mio, au
lieu de `/system/toolchain`, faute de `/system`), 2 (`-C
linker=/toolchain/bin/wild`, passé par le programme, la cible gardant
`rust-lld` sur l'hôte ; lien d'un `bonjour` par `wild` sur l'hôte),
3 (`wild` sans `mmap`, lecture en tampon ; parallélisme non borné à
part : `rayon` prend `available_parallelism`) et 4 (`rustc` lance
`wild`, espace de noms hérité) sont faites ; 5 et 6 sont reportées
comme ci-dessus.

**Preuves**

| Scénario | Critère |
|---|---|
| `hello-on-silex` | dans le shell : `rustc hello.rs` puis `./hello` → `Bonjour depuis Silex, compilé sur Silex` ; temps < 1 s sous KVM (É5, 10) |
| `hello-repro` | SHA-256 de `hello` construit sur Silex = celui construit sur l'hôte par le même `rustc` (Cranelift, mêmes options : `--remap-path-prefix`, `-C codegen-units=1`, `SOURCE_DATE_EPOCH`) |
| `rustc-ui-smoke` | 50 tests `tests/ui` choisis (erreurs de type, emprunts) : diagnostics identiques à l'hôte |
| `rustc-quota` | `rustc` sous quota de 256 Mio sur un fichier qui en demande plus → code `OUT_OF_MEMORY`, message localisé du shell |

**Tâches**

1. `/system/toolchain` : arborescence (`bin/rustc`, `bin/wild`,
   `lib/rustlib/x86_64-unknown-silex/lib/*.rlib`), construite par `xtask`,
   lecture seule ; taille consignée. (0.7.1)
2. Cible : `linker = "wild"`, drapeaux par défaut ; test hôte du lien
   d'un `hello` par `wild` pour Silex. (0.7.2)
3. `wild` sur Silex : `memmap2` → lecture en tampon, `libloading` retiré ;
   parallélisme borné par la réserve de `rt`. (0.7.3)
4. `rustc` lance `wild` (namespace hérité, `current_exe` → sysroot) ;
   `hello-on-silex`. (0.7.4)
5. `hello-repro` (premier contrôle de reproductibilité, un seul fichier).
   (0.7.5)
6. `rustc-ui-smoke`, `rustc-quota`. (0.7.6)
7. Manuel, version 0.8.0.
