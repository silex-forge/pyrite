# Jalon 4.4 — processus, tuyaux, `std::os::silex` (0.5.0)

Plan du jalon 4.4 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**État (0.5.0, livré en une version, sur Basalte 0.12.0)** : arguments,
environnement, dossier courant, identifiant et nombre de cœurs réels ;
relais de faute (débordement de pile écrit, autre faute refaite) ;
`Command` (lancement depuis l'image de démarrage ou un chemin, `wait`,
`try_wait`, `kill`, code, faute visible), tuyaux sur anneau en mémoire
partagée (anneau essayé sur l'hôte et sous Miri), `std::os::silex`
(`grant`, `quota`, `fault`, `named_handle`, `AsRawHandle`). Scénario
livré : `std-process` (avec et sans KVM) ; `std-pile` dit désormais le
débordement. Écarts :

- pas d'espace de noms (`std-process-ns`, `CommandExt::namespace`) :
  Basalte 0.13.0 en a la forme (`Loader::spawn_in`, `Launch::namespace`),
  mais le sous-arbre servi attend Ardoise 0.16.0 ; à faire après elle ;
- journal et fichiers chez l'enfant d'un service : depuis 0.5.1, par
  `log+give` et `endpoint:fs+give` au manifeste (Basalte 0.13.0, A22) ;
  sans eux, `std` relaie la sortie héritée par un tuyau et l'enfant n'a
  pas de fichiers (scénario `std-process-relais`) ;
- `std-pipe-stress` réduit à 1 Mio par `cat` sur 1 cœur (Basalte 0.12.0
  compte 1 cœur pour les fils) ; `std-kill` fondu dans `std-process`
  (l'enfant d'un enfant tué n'est pas essayé) ;
- `Command::output()` d'un programme trivial : 0,24 ms avec KVM, 6,3 ms
  sans (cible < 5 ms).

**Prouve** : `std::process::Command` lance, attend, relie par tuyaux ;
l'enfant ne reçoit que ce qu'on nomme ; l'héritage d'espace de noms des
outils (Q4) est tranché et testé.

**Prérequis amont** : A4 (règle d'héritage décidée dans le format du bloc
de démarrage), 3.6 (shell, `run`).

**Preuves** : scénario `std-process` d'É4 (11), plus :

| Ajout | Ce qu'il prouve |
|---|---|
| `std-process-ns` | enfant lancé par `Command` sans option → exactement la règle décidée (Q4) ; avec `CommandExt::namespace("/src", …)` → `/src` en plus ; un enfant ne peut **jamais** recevoir un préfixe que le parent n'a pas |
| `std-pipe-stress` | 8 paires producteur/consommateur, 64 Mio chacune, `-smp 8` ; somme FNV vérifiée ; l'écrivain tué → fin de fichier chez le lecteur |
| `std-kill` | `Child::kill` → statut `KILLED` ; enfant d'un enfant tué aussi (N8) |

**Tâches**

1. Hôte : `silex-ring` (anneau d'octets, deux notifications) sous `loom`
   et `silex-interleave` ; fin de fichier à la mort de l'écrivain. (0.4.1)
2. ∥ `sys/pipe/silex.rs`, `Stdio::{piped, inherit, null}`. (0.4.2)
3. ∥ `sys/process/silex.rs` : `Command` → `silex-spawn`, `args`, `env`,
   `current_dir`, `wait`, `try_wait`, `kill`, statut depuis
   `process_status`. (0.4.3)
4. `std::os::silex` (`CommandExt::{grant, namespace, quota}`,
   `AsHandle`, lecture du bloc de démarrage) ; règle d'héritage Q4. (0.4.4)
5. Scénarios `std-process`, `std-process-ns`, `std-pipe-stress`,
   `std-kill`. (0.4.5)
6. Mesure `Command::output()` trivial (< 5 ms). (0.4.6)
7. Manuel, conception, version 0.5.0.
