# Jalon 4.4 — processus, tuyaux, `std::os::silex` (0.5.0)

Plan du jalon 4.4 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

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
