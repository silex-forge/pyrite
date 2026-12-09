# Jalon 5.3 — macros procédurales en processus ; assembleur ; `edit` (0.9.0)

Plan du jalon 5.3 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : une crate qui dérive `serde::Serialize` se compile sur Silex ;
la macro tourne **sans aucune capacité** ; l'assembleur en ligne et global
du projet s'assemble sur Silex ; on édite un fichier dans le terminal.

**Preuves**

| Scénario | Critère |
|---|---|
| `proc-macro` | crate avec `#[derive(Serialize)]` (vendue) compilée et exécutée sur Silex |
| `proc-macro-sandbox` | une macro de test qui tente d'ouvrir `/src/…` et `/data/…` → `NotFound` dans les deux cas ; une macro qui panique → diagnostic de `rustc`, `rustc` ne meurt pas ; une macro qui boucle → tuée à l'échéance, diagnostic |
| `asm-on-silex` | une crate avec `asm!` et `global_asm!` (corpus tiré du noyau : entrée, `usercopy`) assemblée par `silex-as` ; octets du `.o` égaux à ceux de l'hôte |
| `edit` | frappes injectées → fichier enregistré, vérifié par `xtask disk get` |

**Tâches**

1. Hôte : protocole `silex-pm` (trames longueur + charge, messages du pont
   `proc_macro` tels quels) ; tests de trames tronquées, trop longues,
   hors ordre. (0.8.1)
2. Correctif `rustc` : côté `rustc_expand`, client qui lance l'exécutable
   de la macro (au lieu de `dlopen`) et relaie le pont ; macro construite
   en **exécutable statique** (type de crate `proc-macro` → lien en
   exécutable avec un point d'entrée qui sert le pont). Éprouvé d'abord
   sur l'hôte Linux. (0.8.2)
3. Lancement de la macro : aucun espace de noms, aucune capacité nommée
   hors les deux tuyaux, quota mémoire et échéance ; `proc-macro-sandbox`.
   (0.8.3)
4. ∥ Hôte : `silex-as` sur l'encodeur `iced-x86` : corpus extrait sur
   l'hôte (texte que cg_clif écrit pour chaque `asm!`/`global_asm!` du
   projet, capturé avec `CG_CLIF_FORCE_GNU_AS` et un `as` enregistreur),
   comparaison octet à octet avec GNU `as` ; directives limitées au
   corpus, refus explicite du reste. (0.8.4)
5. ∥ `edit` (`std` + `silex-term`) ; tests de l'hôte du tampon de texte
   (annuler, sélection) ; scénario `edit`. (0.8.5)
6. `asm-on-silex`. (0.8.6)
7. Manuel, version 0.9.0.
