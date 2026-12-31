# Console

`tunnel-connect-cli` hosts and joins without a window. The examples below run from the folder
that contains the program. After a build, it is `target\release`.

## Start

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

## Background

Add `--background` (or `-b`) to `host` or `join`: the console shows the code or the address,
then gives the terminal back while the tunnels keep running.

```powershell
.\tunnel-connect-cli.exe host "My server" --background
```

If a host does not answer, the console gives the terminal back after about 20 seconds and
keeps trying: check with `status`. Tunnels do not restart after you sign out or reboot.

## Control a running console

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

## Log, uninstall and options

| Command or option | Effect |
|---|---|
| `log [profile]` | Show the last 50 lines of the [log](guide.md#log), even when nothing runs |
| `uninstall` | Delete settings, keys and profiles (see [Uninstall](guide.md#uninstall)) |
| `--keep-profiles` | With `uninstall`, keep the profiles |
| `--lang <en\|fr>` | Choose and remember the language |
| `-h`, `--help` | Show the help |
| `-V`, `--version` | Show the version |

```powershell
.\tunnel-connect-cli.exe log "My server"
```
