# d2-connect

Jouer à Diablo II: Lord of Destruction (1.14d) en « TCP/IP » à distance, sans VPN.
Le lanceur relaie le port 4000 entre deux PC par une connexion pair à pair chiffrée
([iroh](https://github.com/n0-computer/iroh)).

> **Statut : prototype.** Il compile et le tunnel est testé sur un seul PC. Il n'a pas
> encore été essayé avec le jeu ni entre deux réseaux différents.

## Compiler

Il faut Rust 1.91 ou plus récent ([rustup](https://rustup.rs)) et les outils C++ de
Visual Studio 2022.

```powershell
cargo test
```

```powershell
cargo build --release
```

L'exécutable est `target\release\d2-connect.exe`. Ton ami n'a besoin que de ce fichier.

## Jouer

**Hôte**

1. Lance `d2-connect.exe`, choisis « Héberger » et envoie le code à ton ami.
2. Dans le jeu : Other Multiplayer > TCP/IP Game > Host Game.

**Invité**

1. Lance `d2-connect.exe`, choisis « Rejoindre » et colle le code.
2. Dans le jeu : Other Multiplayer > TCP/IP Game > Join Game, adresse `127.0.0.1`.

Si le jeu s'ouvre sur Battle.net, reviens au menu principal.

Options : `--game <chemin>` si le jeu est installé ailleurs, `--no-game` pour ne pas
le lancer.

## Limites

- La mise en relation passe par les serveurs publics d'iroh (projet n0). Si la
  connexion directe échoue, le trafic chiffré transite aussi par leurs relais.
- Toute personne qui possède le code peut se connecter tant que le lanceur de l'hôte
  est ouvert.

## À vérifier en jeu

- Diablo II accepte-t-il `127.0.0.1` dans « Join Game » ?
- Le seul port TCP 4000 suffit-il ?
