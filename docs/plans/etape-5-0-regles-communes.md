# Étape 5 — plans des jalons (compilateur sur Silex), stratégie S1

Date : 2026-12-09 · Statut : plan, aucun code · Conception :
[`../design/etape-5-compilateur.md`](../design/etape-5-compilateur.md)
(« É5 ») · Étude et stratégie : [`../etude/faisabilite.md`](../etude/faisabilite.md)
(4.3) · Questions ouvertes (Q1…) : [`../design/questions-ouvertes.md`](../design/questions-ouvertes.md)
· Exigences amont (A1…) : [`../exigences-amont.md`](../exigences-amont.md)
· Modèle de forme : les plans de jalons du dépôt Silex
(`docs/plans/2026-12-08-silex-jalon-1.6-messages.md`).

Les chemins `lib/…`, `user/…`, `kernel/…`, `boot/`, `xtask` et les
scénarios QEMU désignent le dépôt Silex ; voir Q17 pour le partage du
code entre Silex et Pyrite.

Un fichier par jalon :
[5.1](etape-5-1-rustc-construit-sur-l-hote.md) ·
[5.2](etape-5-2-hello-world-sur-silex.md) ·
[5.3](etape-5-3-macros-assembleur-edit.md) ·
[5.4](etape-5-4-sbuild-premier-crate-du-noyau.md) ·
[5.5](etape-5-5-xtask-espace-utilisateur.md) ·
[5.6](etape-5-6-silex-construit-silex.md) ·
[5.7](etape-5-7-reproductibilite-llvm-cranelift.md).

Stratégie retenue (S1 ajustée, décidée le 2026-12-09) : `rustc` 1.96.0
(version à ré-épingler, Q11) construit **sur l'hôte**
pour l'hôte `x86_64-unknown-silex`, **lié statiquement**, avec le seul
moteur Cranelift comme moteur par défaut (`[target.x86_64-unknown-silex]
codegen-backends = ["cranelift"]`) ; éditeur de liens `wild` ; assembleur
`silex-as` ; macros procédurales **en processus** (pont `proc_macro` par
tuyaux) ; pilote de construction **`sbuild`** ; `cargo` n'est pas porté.

Numérotation (versions de Pyrite) : 5.N → 0.(6+N).0 ; tâche k →
0.(5+N).k.

## Règles communes

- Tests d'abord ; logique pure (`silex-as`, `sbuild`, `silex-pe`,
  protocole des macros, `repro-diff`) dans des crates testées sur l'hôte
  et sous Miri ; scénarios QEMU pour le reste.
- **Chaque binaire de la chaîne est d'abord éprouvé sur l'hôte Linux**
  (même source, cible Linux) avant de l'être sur Silex : un échec sur
  Silex doit être un défaut de Silex, pas de l'outil.
- **Contrôle « Cranelift » permanent** : `xtask check-codegen` désassemble
  (crate `iced-x86`) le texte du noyau et du chargeur et refuse toute
  instruction MMX/SSE/AVX et tout accès sous `rsp` dans un gestionnaire
  d'interruption (zone rouge) — sur l'hôte dès 5.1, sur Silex en 5.6.
- Machine de développement : 8 Gio, 8 processeurs, KVM ; disque de
  données ≥ 32 Gio (exigence amont A6).
- Mesure à chaque jalon (CHANGELOG) : temps, mémoire de pointe
  (`process_status`), nombre de lancements de processus.

## Ce qui est parallélisable sur toute l'étape

- `silex-as` (5.3-4), `silex-pe` (5.1-5), `sbuild` (5.4-1), `repro-diff`
  (5.7-1) sont des crates de logique pure, sans dépendance entre elles :
  quatre chantiers indépendants **dès 5.1**, sur l'hôte.
- Le correctif `rustc` (statique, macros) et le portage de `wild` sont
  indépendants jusqu'à 5.2-4.
