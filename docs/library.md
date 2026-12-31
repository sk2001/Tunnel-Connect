# Tunnel-Connect native library

Use the tunnels of Tunnel-Connect inside your own application: C, C++, C#, Python and any
language that can call a C library. Rust applications can use the [crate](#rust) directly.
Your application connects to the Tunnel-Connect application of the same major version.

- [Get the library](#get-the-library)
- [How it works](#how-it-works)
- [C and C++](#c-and-c) · [C#](#c) · [Python](#python) · [Rust](#rust)
- [Function reference](#function-reference)
- [Status](#status) and [commands](#commands)
- [Troubleshooting](#troubleshooting)

## Get the library

| | Windows x86_64 | Linux x86_64 |
|---|---|---|
| Release archive | `tunnel-connect-lib-windows-x86_64.zip` | `tunnel-connect-lib-linux-x86_64.tar.gz` |
| Library | `tunnel_connect_ffi.dll` | `libtunnel_connect_ffi.so` |
| To link with MSVC | `tunnel_connect_ffi.dll.lib` | |
| Header | `tunnel_connect.h` | `tunnel_connect.h` |

A 64-bit library only loads in a 64-bit application. To build it from the repository:

```powershell
cargo build --release -p tunnel-connect-ffi
```

The files are then in `target/release`, and the header in `ffi/include`.

## How it works

1. `tc_open` with a folder of your own: it keeps your profiles, keys and log. Do not use the
   folder of the Tunnel-Connect application: only one instance at a time can use a folder.
2. To host: `tc_save_profile`, then `tc_host`. To join: `tc_join` with a code.
3. Ask for the state regularly (every 100 ms to 1 s): there are no callbacks.
4. `tc_close` before your application exits, so that the other side is warned.

A **host** is usable when its state is `TC_STATE_READY`: give its code to the other person. A
**guest** is connected at `TC_STATE_CONNECTED`: point your program at the address returned by
`tc_address`, on the ports of the host.

**Rules**

- All text is UTF-8.
- Release every string returned by the library with `tc_free_string`, never with `free`,
  `delete` or your own allocator. `tc_version` is the exception: do not release it.
- A failure returns `TC_ERROR` or `NULL`; `tc_last_error`, on the same thread, says why.
- An instance can be used from several threads, but `tc_close` must be the last call.

## C and C++

```c
#include <stdio.h>
#include "tunnel_connect.h"

int main(void)
{
    uint64_t tunnel = 0;
    tc_instance *tc = tc_open("my-app-data");
    if (!tc || tc_save_profile(tc, "Game", "25565/tcp") != TC_OK
        || tc_host(tc, "Game", &tunnel) != TC_OK) {
        char *error = tc_last_error();
        fprintf(stderr, "%s\n", error);
        tc_free_string(error);
        tc_close(tc);
        return 1;
    }

    /* Read the code once tc_tunnel_state(tc, tunnel) is TC_STATE_READY. */
    puts("Press Enter to stop.");
    getchar();
    tc_close(tc);
    return 0;
}
```

The complete example, `examples/c/example.c` (in the repository, `ffi/examples`), waits for
the code and can also join. To build it from the repository, in an "x64 Native Tools Command
Prompt":

```bat
cl /utf-8 /I ffi\include ffi\examples\c\example.c target\release\tunnel_connect_ffi.dll.lib /Fe:target\release\example.exe
target\release\example.exe
```

On Linux:

```bash
cc -I ffi/include ffi/examples/c/example.c -L target/release -ltunnel_connect_ffi -o example
LD_LIBRARY_PATH=target/release ./example
```

## C#

Copy `examples/csharp/TunnelConnect.cs` into your project (.NET 8 or later, with
`AllowUnsafeBlocks`) and put the library next to your executable. The wrapper releases the
strings, throws `TunnelConnectException` on failure and closes the instance on `Dispose`.

```csharp
using var tc = new TunnelConnect("my-app-data");
tc.SaveProfile("Game", "25565/tcp");
var tunnel = tc.Host("Game");

while (tc.State(tunnel) is TunnelState.Starting) Thread.Sleep(100);
if (tc.State(tunnel) is TunnelState.Ready) Console.WriteLine(tc.Code(tunnel));
Console.ReadLine();
```

To run the complete example from the repository:

```powershell
dotnet run --project ffi/examples/csharp
```

In a release archive, add `-p:NativeDir=../..`.

## Python

Python calls the library with `ctypes`, from the standard library. Declare the return type of
the functions that give a string as `c_void_p`, or the string cannot be released:
`examples/python/example.py` has a `load()` and a `take()` function you can reuse.

```powershell
python ffi/examples/python/example.py
```

In a release archive, set `TUNNEL_CONNECT_LIB` to the path of the library.

## Rust

Without its default features, the crate has no window dependencies:

```toml
[dependencies]
tunnel-connect = { git = "https://github.com/sk2001/Tunnel-Connect", default-features = false }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "time"] }
anyhow = "1"
```

```rust
use std::{sync::Arc, time::Duration};

use tunnel_connect::{
    Instance, Manager, Network, Status,
    profile::{Profile, Store},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let folder = std::path::PathBuf::from("my-app-data");
    // Keeps other copies away from the same keys.
    let _lock = Instance::acquire(&folder)?.expect("folder already in use");
    let store = Store::new(folder);
    let id = store.create(&Profile {
        name: "Game".into(),
        ports: vec!["25565/tcp".parse()?],
        code: None,
        autostart: false,
    })?;
    let mut manager = Manager::new(
        tokio::runtime::Handle::current(),
        store,
        Network::Public,
        Arc::new(|| {}), // called on each change
    );
    let tunnel = manager.host(&id)?;

    loop {
        let snapshot = manager.snapshots().into_iter().find(|(n, _)| *n == tunnel);
        let snapshot = snapshot.expect("tunnel").1;
        match snapshot.status {
            Status::Starting => tokio::time::sleep(Duration::from_millis(100)).await,
            Status::Ready => break println!("{}", snapshot.code.unwrap_or_default()),
            status => break println!("{status:?}"),
        }
    }
    tokio::time::sleep(Duration::from_secs(60)).await;
    Manager::shutdown(manager).await;
    Ok(())
}
```

`Store::create` adds a new profile at each run: keep the identifier it returns, or look for an
existing one with `Store::find`. The crate is not published on crates.io, and its Rust API can
change between versions: pin a commit with `rev`. Releases up to 2.1.2 do not have these features.

## Function reference

| Function | Returns | Role |
|---|---|---|
| `tc_version()` | text, not to be released | Library version |
| `tc_open(folder)` | instance or `NULL` | Open your data folder, created if needed |
| `tc_close(instance)` | | Stop the tunnels and free; up to 3 seconds |
| `tc_last_error()` | text | Reason of the last failure on this thread |
| `tc_free_string(text)` | | Release a text of the library |
| `tc_set_machine_name(instance, name)` | `TC_OK` / `TC_ERROR` | Name shown to hosts |
| `tc_set_relay(instance, url)` | `TC_OK` / `TC_ERROR` | Your [relay][relay]; `NULL` for the public ones |
| `tc_save_profile(instance, name, ports)` | `TC_OK` / `TC_ERROR` | Create or update a profile; ports such as `"25565/tcp,19132/udp"` |
| `tc_host(instance, profile, &tunnel)` | `TC_OK` / `TC_ERROR` | Host a saved profile |
| `tc_join(instance, code, &tunnel)` | `TC_OK` / `TC_ERROR` | Join a host |
| `tc_tunnel_state(instance, tunnel)` | `TC_STATE_*` or `TC_ERROR` | State of one tunnel |
| `tc_code(instance, tunnel)` | text or `NULL` | Code of the tunnel |
| `tc_address(instance, tunnel)` | text or `NULL` | Guest: local address to use |
| `tc_status(instance)` | text or `NULL` | All tunnels, as JSON |
| `tc_command(instance, json)` | `TC_OK` / `TC_ERROR` | Stop, kick, ban, new code… |

Set the relay before hosting. For joined tunnels, set it before the first `tc_join` of the
instance.

## Status

`tc_status` returns:

```json
{"tunnels": [{
  "tunnel": 1, "role": "host", "title": "Game", "status": "ready",
  "code": "…", "ports": ["25565/tcp"], "address": null, "error": null,
  "traffic": {"path": null, "latency_ms": null, "sent": 0, "received": 0, "open": 0},
  "machines": [{"id": "…", "name": "PC", "status": "connected", "since_seconds": 12,
    "traffic": {"path": "direct", "latency_ms": 8.5, "sent": 120, "received": 64, "open": 1}}],
  "banned": [{"id": "…", "name": "PC"}]
}]}
```

| `status` | `tc_tunnel_state` |
|---|---|
| `starting` | `TC_STATE_STARTING` (0) |
| `ready` | `TC_STATE_READY` (1) |
| `connecting` | `TC_STATE_CONNECTING` (2) |
| `connected` | `TC_STATE_CONNECTED` (3) |
| `reconnecting` | `TC_STATE_RECONNECTING` (4) |
| `kicked` | `TC_STATE_KICKED` (5) |
| `banned` | `TC_STATE_BANNED` (6) |
| `failed` | `TC_STATE_FAILED` (7) |

## Commands

`tc_command` takes one of these. `machine` is the full `id` of the status.

| JSON | Applies to |
|---|---|
| `{"command":"stop","tunnel":1}` | any tunnel |
| `{"command":"kick","tunnel":1,"machine":"…"}` | host |
| `{"command":"ban","tunnel":1,"machine":"…","new_code":true}` | host |
| `{"command":"unban","tunnel":1,"machine":"…"}` | host |
| `{"command":"new-code","tunnel":1}` | host |
| `{"command":"change-code","tunnel":1,"code":"…"}` | guest |
| `{"command":"reconnect","tunnel":1}` | guest |

A command is applied shortly after the call returns: read the status to see its effect.

## Troubleshooting

| Problem | Cause and solution |
|---|---|
| `this folder is already in use` | Another instance or process uses it: choose your own folder |
| State `failed` | Read `error` in `tc_status`: relay unreachable, port already used… |
| `no code yet`, `no address yet` | Wait for the `ready` or `connected` state |
| The library does not load | Wrong architecture, or the file is not next to the executable |
| Accents are damaged in C# or Python | Pass and read the text as UTF-8 |

## Security and licences

Your folder contains private keys: keep it private. The hosted ports are those of the PC that
runs your application, and anyone who has the code can reach them.

When you distribute the library, include `LICENSE-MIT`, `LICENSE-APACHE` and
`THIRD-PARTY-LICENSES.txt`.

[relay]: https://github.com/sk2001/Tunnel-Connect/blob/main/docs/relay.md
