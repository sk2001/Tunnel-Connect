# d2-connect

Jouer à Diablo II: Lord of Destruction (1.14d) en « TCP/IP » à distance, sans VPN.
La fenêtre `d2-connect` relaie le port 4000 entre deux PC par une connexion pair à pair chiffrée
([iroh](https://github.com/n0-computer/iroh)).

> **Statut : prototype.** Il compile et le tunnel est testé sur un seul PC. Il n'a pas
> encore été essayé avec le jeu ni entre deux réseaux différents.

## Télécharger

Les [releases](https://github.com/sk2001/d2-connect/releases) contiennent une archive
pour Windows (`.zip`) et une pour Linux (`.tar.gz`), en x86_64. Les exécutables ne sont
pas signés.

Sous Linux, Diablo II tourne avec Wine et d2-connect en natif. Il faut une session X11
ou Wayland avec `libxkbcommon-x11`. Cette combinaison n'a pas été essayée.

Pour publier une version, pousse un tag :

```powershell
git tag v0.1.0
```

```powershell
git push origin v0.1.0
```

## Compiler

Il faut Rust 1.95 ou plus récent ([rustup](https://rustup.rs)) et les outils C++ de
Visual Studio 2022.

```powershell
cargo test
```

```powershell
cargo build --release
```

La fenêtre est `target\release\d2-connect.exe` : ton ami n'a besoin que de ce fichier.

## Jouer

**Hôte**

1. Lance `d2-connect.exe`, clique sur « Héberger », puis « Copier le code » et envoie-le à ton ami.
2. Dans le jeu : Other Multiplayer > TCP/IP Game > Host Game.

**Invité**

1. Lance `d2-connect.exe`, colle le code et clique sur « Rejoindre ».
2. Dans le jeu : Other Multiplayer > TCP/IP Game > Join Game, adresse `127.0.0.1`.

Lance le jeu toi-même. S'il s'ouvre sur Battle.net, reviens au menu principal. Garde la
fenêtre de `d2-connect` ouverte pendant la partie.

## Langue

L'anglais est la langue par défaut. Le sélecteur `EN` / `FR`, en haut de la fenêtre,
change la langue ; le choix est conservé dans `%APPDATA%\d2-connect\language`.
Les noms de boutons cités dans ce guide sont ceux de l'interface française. La console
utilise le même réglage et accepte `--lang en` ou `--lang fr`.

## En console

`d2-connect-cli.exe` fait la même chose sans fenêtre :

```powershell
.\target\release\d2-connect-cli.exe host
```

```powershell
.\target\release\d2-connect-cli.exe join <code>
```

## Limites

- La mise en relation passe par les serveurs publics d'iroh (projet n0). Si la
  connexion directe échoue, le trafic chiffré transite aussi par leurs relais.
- Toute personne qui possède le code peut se connecter tant que la session de l'hôte
  est ouverte.

## À vérifier en jeu

- Diablo II accepte-t-il `127.0.0.1` dans « Join Game » ?
- Le seul port TCP 4000 suffit-il ?
