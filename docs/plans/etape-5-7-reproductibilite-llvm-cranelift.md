# Jalon 5.7 — image amorçable identique au bit près ; LLVM contre Cranelift (0.13.0)

Plan du jalon 5.7 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : la même arborescence de démarrage (noyau, chargeur PE, image
initiale, disque de données) construite sur l'hôte (Cranelift, `wild`,
`silex-as`, `sbuild`) et sur Silex est **identique octet pour octet**.

**Preuves**

| Scénario | Critère |
|---|---|
| `repro` | SHA-256 de chaque fichier de l'arborescence et de l'image de données égaux ; sinon `xtask repro-diff` (section par section, symbole par symbole) rend une liste vide de différences inexpliquées |
| `repro-smp` | construction sur Silex sous `-smp 1` et `-smp 8` : identiques (ordre de parallélisme sans effet) |
| `llvm-vs-clif` | mesures d'É5 (7.4) : démarrage, latences des scénarios, tailles |

**Tâches**

1. Hôte : `repro-diff` (ELF et PE : en-têtes, sections, symboles,
   relocations ; chemins et dates repérés) ; tests sur paires fabriquées.
   (0.12.1)
2. Sources de non-reproductibilité : chemins (`--remap-path-prefix`),
   ordre des entrées de `wild` et de `sbuild` (trié), dates
   (`SOURCE_DATE_EPOCH` pour l'image silexfs), `codegen-units` fixé,
   parallélisme de `wild` déterministe (à vérifier). (0.12.2)
3. `repro`, `repro-smp`. (0.12.3)
4. `llvm-vs-clif` ; décision mécanique d'É5 (7.4) consignée. (0.12.4)
5. Manuel, README (système minimal viable), version 0.13.0.

**État (0.19.0)** : ramené au noyau, le reste attend les tâches 2 à 4 de
5.6 (chargeur, `xtask` sous Silex). Livrés (conception 11.12) :
`repro-diff` (`toolchain/controle`, essais sur paires fabriquées) ;
`check-codegen`, dû depuis 5.1 ; `repro` : le noyau construit sous Silex
identique à l'octet à celui de l'hôte par la même chaîne, dans
`kernel-on-silex` ; `repro-smp` : identique sous Silex à 4 cœurs
(`sbuild -j 2`) et sur l'hôte en `-j 6` — mais ce noyau ne démarre pas
encore sur 4 cœurs (piles des autres cœurs de Basalte, R9) ;
`llvm-vs-clif` (`scripts/llvm-contre-clif.sh`) et décision mécanique de
7.4 : les versions livrées restent construites par LLVM. Restent : le
chargeur PE, l'arborescence et l'image de données entières, `-smp 8`.
