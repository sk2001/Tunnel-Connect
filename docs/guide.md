# User guide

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

## Language

English is the default. The `EN` / `FR` selector at the top of the window changes the
language. The console version uses the same setting and accepts `--lang en` or `--lang fr`.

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
