# Tunnel-Connect

Play Diablo II: Lord of Destruction (1.14d) "TCP/IP" games remotely, without a VPN.
The `tunnel-connect` window relays port 4000 between two PCs over an encrypted peer-to-peer
connection ([iroh](https://github.com/n0-computer/iroh)).

## Download

The [releases](https://github.com/sk2001/Tunnel-Connect/releases) contain one archive for
Windows (`.zip`) and one for Linux (`.tar.gz`), both x86_64. The executables are not
signed.

On Linux, Diablo II runs under Wine and tunnel-connect runs natively. It needs an X11 or
Wayland session with `libxkbcommon-x11`. This combination has not been tried.

To publish a version, push a tag:

```powershell
git tag v1.0.1
```

```powershell
git push origin v1.0.1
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

On Windows, the window is `target\release\tunnel-connect.exe`: your friend only needs that
file.

## Play

**Host**

1. Start `tunnel-connect`, click "Create a game", then "Copy code" and send it to your friend.
2. In game: Other Multiplayer > TCP/IP Game > Host Game.

**Guest**

1. Start `tunnel-connect`, paste the code and click "Connect".
2. In game: Other Multiplayer > TCP/IP Game > Join Game, address `127.0.0.1`.

Start the game yourself. If it opens on Battle.net, go back to the main menu. Keep the
`tunnel-connect` window open while you play.

## Language

English is the default. The `EN` / `FR` selector at the top of the window changes the
language. The choice is saved in `%APPDATA%\tunnel-connect\language` on Windows, and in
`~/.config/tunnel-connect/language` (or under `$XDG_CONFIG_HOME`) on Linux. The console
version uses the same setting and accepts `--lang en` or `--lang fr`.

## Console

`tunnel-connect-cli` does the same without a window:

```powershell
.\target\release\tunnel-connect-cli.exe host
```

```powershell
.\target\release\tunnel-connect-cli.exe join <code>
```

## Limitations

- Peers find each other through the public iroh servers (n0 project). If a direct
  connection fails, the encrypted traffic also goes through their relays.
- Anyone who has the code can connect while the host's session is open.
