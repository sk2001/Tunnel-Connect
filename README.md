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

The archives of the versions after 2.2.0 have a provenance attestation: it shows that they
were built by the release workflow of this repository. To check a download with the
[GitHub CLI](https://cli.github.com):

```bash
gh attestation verify tunnel-connect-windows-x86_64.zip --repo sk2001/Tunnel-Connect
```

Versions 2.x connect to each other. Version 2 cannot connect to version 1: the host and every
guest must update together.

## Quick start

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

## Documentation

| Document | Content |
|---|---|
| [User guide](docs/guide.md) | Profiles, options, codes, machines, language, log, uninstall |
| [Console](docs/console.md) | `tunnel-connect-cli`, background mode and its commands |
| [Your own relay](docs/relay.md) | Install and choose an `iroh-relay` server |
| [Native library](docs/library.md) | Use the tunnels from C, C++, C#, Python or Rust |
| [Development](docs/development.md) | Build, test and publish |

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
you pass the program on, pass these files with it.
