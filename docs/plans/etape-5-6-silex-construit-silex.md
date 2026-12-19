# Jalon 5.6 — le noyau entier, le chargeur ; Silex construit Silex (0.12.0)

Plan du jalon 5.6 · Règles communes : [etape-5-0-regles-communes.md](etape-5-0-regles-communes.md)

**Prouve** : l'arborescence de démarrage complète est produite sur Silex
et démarre.

**Prérequis** : `clif-kernel` vert sur l'hôte depuis 5.1.

**Preuves** : scénario `self-host` d'É5 (11) ; `check-codegen` exécuté sur
Silex sur le noyau qu'il vient de construire ; scénario `kernel-on-silex`
intermédiaire : le noyau seul construit sur Silex, le reste de l'hôte,
démarre et passe `boot`.

**Tâches**

1. `kernel-on-silex` (noyau seul, `linker.ld` par `wild`). **Livré en
   0.18.0** : `sbuild` construit `basalte-kernel` sous Silex, `wild` le lie
   selon `linker.ld` (correctif PHDRS de `libwild`), le noyau démarre
   (`scripts/scenario-noyau-entier.sh`, avec et sans KVM) ; Basalte
   0.17.2 (d567399) pour la pile de démarrage (cadres de Cranelift, conception
   11.11).
2. Chargeur : cible `x86_64-unknown-uefi` remplacée par une construction
   ELF puis `silex-pe` **aussi sur l'hôte** (Q6) ; démarrage OVMF. (0.11.2)
3. `xtask build --target-all` sur Silex → `/exchange/boot`. (0.11.3)
4. `self-host` : l'hôte démarre l'arborescence, rejoue `stage3` et
   `std-tests`. (0.11.4)
5. Manuel, version 0.12.0.
