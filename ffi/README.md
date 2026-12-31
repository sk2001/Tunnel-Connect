# Tunnel-Connect native library

The tunnels of Tunnel-Connect inside your own application, through a C interface: C, C++, C#,
Python and any language that can call a C library. The functions and their rules are in
[tunnel_connect.h](include/tunnel_connect.h). It connects to the Tunnel-Connect application of
the same major version.

## Files

| | Windows x86_64 | Linux x86_64 |
|---|---|---|
| Release archive | `tunnel-connect-lib-windows-x86_64.zip` | `tunnel-connect-lib-linux-x86_64.tar.gz` |
| Library | `tunnel_connect_ffi.dll` | `libtunnel_connect_ffi.so` |
| To link with MSVC | `tunnel_connect_ffi.dll.lib` | |

A 64-bit library only loads in a 64-bit application.

To build it from the repository:

```powershell
cargo build --release -p tunnel-connect-ffi
```

## Use

1. `tc_open` with a folder of your own. Do not use the folder of the Tunnel-Connect
   application: only one instance at a time can use a folder.
2. `tc_save_profile` then `tc_host`, or `tc_join` with a code. To use
   [your own relay](../README.md#your-own-relay), call `tc_set_relay` before.
3. Ask for the state regularly, for example every second: there are no callbacks.
4. `tc_close` before your application exits.

The folder contains private keys: keep it private. The hosted ports are those of the PC that
runs your application, and anyone who has the code can reach them.

When you distribute the library, include `LICENSE-MIT`, `LICENSE-APACHE` and
`THIRD-PARTY-LICENSES.txt`.

## Status

`tc_status` returns:

```json
{"tunnels": [{
  "tunnel": 1, "role": "host", "title": "Example", "status": "ready",
  "code": "…", "ports": ["25565/tcp"], "address": null, "error": null,
  "traffic": {"path": null, "latency_ms": null, "sent": 0, "received": 0, "open": 0},
  "machines": [{"id": "…", "name": "PC", "status": "connected", "since_seconds": 12,
    "traffic": {"path": "direct", "latency_ms": 8.5, "sent": 120, "received": 64, "open": 1}}],
  "banned": [{"id": "…", "name": "PC"}]
}]}
```

`status` is one of `starting`, `ready`, `connecting`, `connected`, `reconnecting`, `kicked`,
`banned`, `failed`.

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

## Examples

Each one hosts port 25565/tcp and prints the code. Give it that code on another PC to join.
They keep their data in `tc-data`, in the current folder.

**C** (also valid as C++), from an "x64 Native Tools Command Prompt", in the repository:

```bat
cl /utf-8 /I ffi\include ffi\examples\c\example.c target\release\tunnel_connect_ffi.dll.lib /Fe:target\release\example.exe
target\release\example.exe
```

On Linux:

```bash
cc -I ffi/include ffi/examples/c/example.c -L target/release -ltunnel_connect_ffi -o example
LD_LIBRARY_PATH=target/release ./example
```

**C#** (.NET 8 or later). `TunnelConnect.cs` is a wrapper you can copy:

```powershell
dotnet run --project ffi/examples/csharp
```

**Python** (3.8 or later, standard library only):

```powershell
python ffi/examples/python/example.py
```

In a release archive, the files are at its root: adapt the paths, set
`-p:NativeDir=../..` for C# and `TUNNEL_CONNECT_LIB` to the library for Python.
