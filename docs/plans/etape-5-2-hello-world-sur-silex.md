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
