# Jalon 5.5 — `xtask` sur Silex ; tout l'espace utilisateur (0.11.0)

Plan du jalon 5.5 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : `xtask build --user` construit tout l'espace utilisateur sur
Silex ; les tests des crates de logique passent sur Silex ; `sbuild`
résout seul les fonctionnalités (plus besoin du plan de l'hôte).

**Preuves** : scénario `xtask-on-silex` d'É5 (11), plus `sbuild-resolve`
(résolution des fonctionnalités par `sbuild` = plan de `cargo metadata`,
sur tout l'espace de travail et sur 20 graphes vendus) ; tests des crates
pures sur Silex **en distinguant** les tests `#[should_panic]`
(exécutés seulement si le déroulement de Cranelift est activé, voir Q8).

**Tâches**

1. Hôte : résolution des fonctionnalités dans `sbuild` (résolveur 2) ;
   propriétés aléatoires contre `cargo metadata`. (0.10.1)
2. ∥ `xtask` compilé pour Silex : étapes en Rust pur (icônes, catalogues,
   CLDR, thème, `silex-pe`, image du disque) ; chaque étape testée sur
   l'hôte puis sur Silex, sorties identiques. (0.10.2)
3. ∥ Décision Q8 (déroulement Cranelift sur Silex) appliquée ;
   `sbuild test`. (0.10.3)
4. `xtask-on-silex` ; temps comparé à l'hôte (< 3× le temps Cranelift
   hôte, É5 10). (0.10.4)
5. Manuel, version 0.11.0.
