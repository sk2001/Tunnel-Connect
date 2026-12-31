# Tunnel-Connect

Share TCP and UDP ports between PCs, without a VPN. A host shares the ports of a profile,
friends join with a code, and their programs connect to a local address as if the server
were on their own PC. The traffic goes through an encrypted peer-to-peer connection
([iroh](https://github.com/n0-computer/iroh)).

![The window of a host with one friend connected](docs/screenshot.png)

## Download

The [releases](https://github.com/sk2001/Tunnel-Connect/releases) contain one archive for
Windows (`.zip`) and one for Linux (`.tar.gz`), both x86_64. The executables are not
signed. On Linux, the window needs an X11 or Wayland session with `libxkbcommon-x11`.

Versions 2.x connect to each other. Version 2 cannot connect to version 1: the host and every
guest must update together.

To publish a version, push a tag:

```powershell
git tag v2.1.2
```

```powershell
git push origin v2.1.2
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

On Windows, the window is `target\release\tunnel-connect.exe`.

## Profiles

A profile is a name and a list of ports. You can create it in the window, or as a YAML file:

```yaml
name: My server
ports:
  - 25565/tcp
  - 19132/udp
```

Each port needs its protocol, `/tcp` or `/udp`: there is no default. A port used with both
protocols takes two lines. A profile saved to join a host also has a `code:` line.

The "Profiles" tab lists the profiles you host and the ones you join apart. A profile with a
`code:` line can only be joined: its ports belong to someone else's host. The window does
not edit it, only the profiles you host.

To host a profile as soon as the window opens, tick "Host when the application opens", or
add `autostart: true` to the file. Versions 2.0.0 and earlier refuse a file with this line.

The files are in `%APPDATA%\tunnel-connect\profiles` on Windows, and in
`~/.config/tunnel-connect/profiles` (or under `$XDG_CONFIG_HOME`) on Linux. Changes to a
hosted profile apply the next time you host it.

## Use

**Host**

1. Start the program or server you want to share.
2. In Tunnel-Connect, create a profile with its ports and click "Host".
3. Click "Copy" next to the code and send it to your friends.

**Guest**

1. Start Tunnel-Connect, paste the code under "Join with a code" and click "Connect".
2. In your program, connect to the address shown, usually `127.0.0.1`. If a port is
   already used on your PC, another address such as `127.0.0.2` is chosen.
3. The host is saved in your profiles: next time, click "Connect" there.

Several tunnels can be active at the same time, hosted or joined. They last as long as
Tunnel-Connect runs: closing the window with an active tunnel asks you to confirm. On
Windows, "—" at the top hides the window in the notification area; click the icon to bring
it back. There is no such button on Linux.

## Options

The "Options" tab holds these settings, kept in `settings.yaml` in the settings folder.

- **Notify me when a machine connects** (Windows): a notification appears when a machine
  joins a hosted tunnel and the window is not in front.
- **Start with Windows** (Windows): Tunnel-Connect starts hidden in the notification area
  when you sign in, and hosts the profiles marked to start. If the network is not ready, it
  tries again. If you move the program, tick the box again.
- **Check GitHub for a new version** (on by default): at startup, the window asks GitHub for
  the latest release and shows a "Download" button if there is one. GitHub sees your IP
  address, as for any visit. Nothing is downloaded or installed. The console version does
  not check.

For its notifications, Tunnel-Connect writes its name and icon in the Windows registry,
under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\TunnelConnect.App`.

## Your own relay

Peers that cannot connect directly go through a relay, by default the public ones of the iroh
project. You can run [iroh-relay](https://github.com/n0-computer/iroh/tree/main/iroh-relay) on
a server with a public address and a domain name, with ports 80/TCP, 443/TCP and 7842/UDP
open. Install the same version as Tunnel-Connect uses:

```bash
cargo install iroh-relay --version 1.7.0 --features server --locked
```

A configuration with a Let's Encrypt certificate:

```toml
enable_quic_addr_discovery = true
enable_metrics = false

[tls]
hostname = "relay.example.com"
cert_mode = "LetsEncrypt"
contact = "you@example.com"
cert_dir = "/var/lib/iroh-relay"
```

```bash
iroh-relay --config-path /etc/iroh-relay.toml
```

Then give its address to Tunnel-Connect, in the "Options" tab or in the console
(`relay default` goes back to the public relays):

```powershell
.\tunnel-connect-cli.exe relay https://relay.example.com
```

The host's relay is the one that counts: guests learn it with the code. It applies to the
tunnels hosted afterwards; restart for joined ones. Finding a host from its code still uses
the public discovery service of the iroh project. A relay accepts everyone by default: see
its `access` options to restrict it.

## Log

The "Log" button opens the settings folder, where `tunnel-connect.log` records the tunnels,
the machines and the errors, in UTC. Codes and keys are masked, but it contains profile
names and PC names: read it before sending it to someone. Above 1 MB it starts again, and
the previous one is kept as `tunnel-connect.log.old`.

## Uninstall

Tunnel-Connect has no installer. Click "Uninstall…" in the "Options" tab, or run:

```powershell
.\tunnel-connect-cli.exe uninstall
```

Close the other copies first. After a confirmation, it deletes its settings, keys, bans,
logs and profiles, and on Windows its two registry entries (notifications and "Start with
Windows"). Keys cannot be recovered: the codes you shared stop working. To keep the
profiles, tick "Keep my profiles" or add `--keep-profiles`. Files that Tunnel-Connect did not
create are left in place. Then delete the program folder yourself.

## Codes

A hosted profile keeps the same code from one time to the next. "New code" replaces it:
connected friends stay connected and receive the new code. A friend who was away receives
it on their next attempt with the old code, if you are hosting the profile and less than
30 days have passed. A guest can also change the code of a tunnel with "Change".

## Machines

The host sees each machine with its status, path (direct or relay), latency and traffic.

- **KICK** closes its connection. It can connect again.
- **BAN** closes its connection and refuses the next ones until you lift the ban. A banned
  person can delete their identity and come back as a new machine, so also change the code.

The PC name is chosen by the guest: only the identifier tells machines apart.

## Console

`tunnel-connect-cli` hosts and joins without a window. The examples below run from the folder
that contains the program. After a build, it is `target\release`.

### Start

| Command | Effect |
|---|---|
| `list` | List the profiles |
| `host <profile>...` | Host one or more profiles, by name |
| `join <code>...` | Join one or more hosts |

```powershell
.\tunnel-connect-cli.exe list
```

```powershell
.\tunnel-connect-cli.exe host "My server"
```

```powershell
.\tunnel-connect-cli.exe join <code>
```

The tunnels last until you press Ctrl+C or enter `stop`.

### Background

Add `--background` (or `-b`) to `host` or `join`: the console shows the code or the address,
then gives the terminal back while the tunnels keep running.

```powershell
.\tunnel-connect-cli.exe host "My server" --background
```

If a host does not answer, the console gives the terminal back after about 20 seconds and
keeps trying: check with `status`. Tunnels do not restart after you sign out or reboot.

### Control a running console

Type these commands in the console itself, without the program name, or run them from another
terminal to reach a console that runs in the foreground or the background.

| Command | Effect |
|---|---|
| `status` | Show the tunnels, codes and machines |
| `new-code [profile]` | Change the code; the name is needed if several profiles are hosted |
| `kick <machine>` | Close its connection |
| `ban <machine>` | Close it and refuse the next ones |
| `ban <machine> new-code` | Same, and change the code |
| `unban <machine>` | Lift the ban |
| `stop` | Stop all tunnels and end the program |

```powershell
.\tunnel-connect-cli.exe status
```

```powershell
.\tunnel-connect-cli.exe new-code "My server"
```

```powershell
.\tunnel-connect-cli.exe stop
```

`<machine>` is the PC name, or the start (4 characters or more) of the identifier shown in
parentheses. In the console itself, `machines` does the same as `status`. Changing the code
of a joined tunnel is only in the window.

These commands cannot drive the window. From another terminal, they go through a local
connection that requires a token kept in the settings folder.

### Log, uninstall and options

| Command or option | Effect |
|---|---|
| `log [profile]` | Show the last 50 lines of the [log](#log), even when nothing runs |
| `uninstall` | Delete settings, keys and profiles (see [Uninstall](#uninstall)) |
| `--keep-profiles` | With `uninstall`, keep the profiles |
| `--lang <en\|fr>` | Choose and remember the language |
| `-h`, `--help` | Show the help |
| `-V`, `--version` | Show the version |

```powershell
.\tunnel-connect-cli.exe log "My server"
```

## Native library

To use the tunnels inside another application (C, C++, C#, Python…), see
[ffi/README.md](ffi/README.md). Each release has a separate library archive for Windows and
for Linux.

## Language

English is the default. The `EN` / `FR` selector at the top of the window changes the
language. The console version uses the same setting and accepts `--lang en` or `--lang fr`.

## Security and limitations

- Anyone who has the code can connect to the ports of the profile while you host it.
- Only the ports of the profile are reachable, on the host's own PC.
- The settings folder contains private keys (`hosts`, `identity.key`): do not share them.
  The files in `profiles` can be shared, but a `code:` line gives access to its host.
- Peers find each other through the public iroh servers (n0 project). If a direct
  connection fails, the encrypted traffic also goes through their relays.
- LAN discovery by broadcast is not relayed.
- Only one copy of Tunnel-Connect runs at a time, window or console, because copies would
  share the same identity. Opening it again shows the window already running.

## License

Tunnel-Connect is licensed under either [MIT](LICENSE-MIT) or
[Apache-2.0](LICENSE-APACHE), at your option. Unless you state otherwise, a contribution you
submit for inclusion is licensed the same way, without additional terms.

The libraries included in the executables keep their own licences, listed in
[THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). Each release archive contains it. If
you pass the program on, pass these files with it. After a change to `Cargo.lock`, update the
list:

```powershell
python tools/third_party_licenses.py
```
