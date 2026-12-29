# d2-connect

Play Diablo II: Lord of Destruction (1.14d) "TCP/IP" games remotely, without a VPN.
The `d2-connect` window relays port 4000 between two PCs over an encrypted peer-to-peer
connection ([iroh](https://github.com/n0-computer/iroh)).

> **Status: prototype.** It builds, and the tunnel has been tested on a single PC. It has
> not yet been tried with the game or between two different networks.

## Download

The [releases](https://github.com/sk2001/d2-connect/releases) contain one archive for
Windows (`.zip`) and one for Linux (`.tar.gz`), both x86_64. The executables are not
signed.

On Linux, Diablo II runs under Wine and d2-connect runs natively. It needs an X11 or
Wayland session with `libxkbcommon-x11`. This combination has not been tried.

To publish a version, push a tag:

```powershell
git tag v0.1.0
```

```powershell
git push origin v0.1.0
```

## Build

You need Rust 1.95 or later ([rustup](https://rustup.rs)). On Windows, you also need the
Visual Studio 2022 C++ build tools. On Debian or Ubuntu:

```bash
sudo apt-get install libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libssl-dev
```

```powershell
cargo test
```

```powershell
cargo build --release
```

On Windows, the window is `target\release\d2-connect.exe`: your friend only needs that
file.

## Play

**Host**

1. Start `d2-connect`, click "Create a game", then "Copy code" and send it to your friend.
2. In game: Other Multiplayer > TCP/IP Game > Host Game.

**Guest**

1. Start `d2-connect`, paste the code and click "Connect".
2. In game: Other Multiplayer > TCP/IP Game > Join Game, address `127.0.0.1`.

Start the game yourself. If it opens on Battle.net, go back to the main menu. Keep the
`d2-connect` window open while you play.

## Language

English is the default. The `EN` / `FR` selector at the top of the window changes the
language. The choice is saved in `%APPDATA%\d2-connect\language` on Windows, and in
`~/.config/d2-connect/language` (or under `$XDG_CONFIG_HOME`) on Linux. The console
version uses the same setting and accepts `--lang en` or `--lang fr`.

## Console

`d2-connect-cli` does the same without a window:

```powershell
.\target\release\d2-connect-cli.exe host
```

```powershell
.\target\release\d2-connect-cli.exe join <code>
```

## Limitations

- Peers find each other through the public iroh servers (n0 project). If a direct
  connection fails, the encrypted traffic also goes through their relays.
- Anyone who has the code can connect while the host's session is open.

## To check in game

- Does Diablo II accept `127.0.0.1` in "Join Game"?
- Is TCP port 4000 alone enough?
