# Jalon 4.2 — fichiers, environnement, temps (0.3.0)

Plan du jalon 4.2 · Règles communes : [etape-4-0-regles-communes.md](etape-4-0-regles-communes.md)

**Prouve** : `std::fs` et `std::env` fonctionnent dans l'espace de noms du
processus, sans racine globale ni fuite par `..`.

**Prérequis amont** : 3.3 et 3.4 (lecture, écriture), A5 (renommage qui
remplace, précisé).

**Preuves** : scénario `std-fs` d'É4 (11), plus :

| Ajout | Ce qu'il prouve |
|---|---|
| `fs::rename` sur un fichier existant | le remplacement est atomique : après une coupure injectée (`fs-crash`), on lit l'ancien ou le nouveau contenu, jamais un mélange |
| `read_dir` de 70 000 entrées | refus propre au-delà de 65 536 (silexfs 8.7), `ErrorKind` stable |
| `Instant` sous `-smp 8` | monotone entre fils (10⁶ lectures croisées) |
| `sleep(Duration::from_millis(1))` | dure entre 1 et 20 ms (battement de 10 ms documenté) |

**Tâches**

1. Hôte : crate `silex-path` (normalisation dans l'espace de noms, plus
   long préfixe, `..` borné, `canonicalize`) — propriétés aléatoires
   contre un modèle ; Miri. (0.2.1)
2. ∥ `sys/fs/silex.rs` : `File` (`open`, `read`, `write`, `seek`,
   `set_len`, `sync_all`, `metadata`), `OpenOptions` → droits de
   `silex-proto-fs` ; `ErrorKind` depuis les codes stables de `rt`. (0.2.2)
3. ∥ `read_dir`, `create_dir(_all)`, `remove_*`, `rename`, `copy`
   (copie par tampons de 1 Mio) ; `symlink`/`hard_link` → `Unsupported`.
   (0.2.3)
4. ∥ `sys/time/silex.rs` (`Instant`, `SystemTime`), `sleep` ;
   `sys/env/silex.rs` en écriture (`set_var` sous `RwLock`,
   `set_current_dir`). (0.2.4)
5. Scénario `std-fs` + vérification hors ligne par `xtask disk ls`. (0.2.5)
6. Mesures : `fs::write` + `read` de 1 Mio (< 10 ms). (0.2.6)
7. Manuel, conception, version 0.3.0.
