"""Hosts a port, or joins a host when a code is given.

python example.py            host port 25565/tcp and print the code
python example.py <code>     join a host and print the address to use

The library is looked for in TUNNEL_CONNECT_LIB, then in target/release.
"""

import ctypes
import json
import os
import sys
import time
from ctypes import POINTER, c_char_p, c_int, c_uint64, c_void_p
from pathlib import Path

NAME = "tunnel_connect_ffi.dll" if os.name == "nt" else "libtunnel_connect_ffi.so"
READY, CONNECTED, FAILED = 1, 3, 7


def load():
    default = Path(__file__).resolve().parents[3] / "target" / "release" / NAME
    library = ctypes.CDLL(os.environ.get("TUNNEL_CONNECT_LIB", str(default)))
    # Returned strings are kept as c_void_p so that they can be freed.
    for name, result, arguments in [
        ("tc_version", c_char_p, []),
        ("tc_last_error", c_void_p, []),
        ("tc_free_string", None, [c_void_p]),
        ("tc_open", c_void_p, [c_char_p]),
        ("tc_close", None, [c_void_p]),
        ("tc_save_profile", c_int, [c_void_p, c_char_p, c_char_p]),
        ("tc_host", c_int, [c_void_p, c_char_p, POINTER(c_uint64)]),
        ("tc_join", c_int, [c_void_p, c_char_p, POINTER(c_uint64)]),
        ("tc_tunnel_state", c_int, [c_void_p, c_uint64]),
        ("tc_status", c_void_p, [c_void_p]),
    ]:
        function = getattr(library, name)
        function.restype, function.argtypes = result, arguments
    return library


tc = load()


def take(pointer):
    """Copies a string of the library, then gives it back."""
    if not pointer:
        raise RuntimeError(take(tc.tc_last_error()))
    try:
        return ctypes.string_at(pointer).decode()
    finally:
        tc.tc_free_string(pointer)


def check(result):
    if result != 0:
        raise RuntimeError(take(tc.tc_last_error()))


def main():
    code = sys.argv[1] if len(sys.argv) > 1 else None
    print("Tunnel-Connect", tc.tc_version().decode())
    instance = tc.tc_open(b"tc-data/guest" if code else b"tc-data/host")
    if not instance:
        raise RuntimeError(take(tc.tc_last_error()))
    try:
        tunnel = c_uint64()
        if code:
            check(tc.tc_join(instance, code.encode(), ctypes.byref(tunnel)))
        else:
            check(tc.tc_save_profile(instance, b"Example", b"25565/tcp"))
            check(tc.tc_host(instance, b"Example", ctypes.byref(tunnel)))

        wanted = CONNECTED if code else READY
        for _ in range(300):
            state = tc.tc_tunnel_state(instance, tunnel)
            if state in (wanted, FAILED):
                break
            time.sleep(0.1)
        status = json.loads(take(tc.tc_status(instance)))
        print(json.dumps(status, indent=2, ensure_ascii=False))
        if state != wanted:
            sys.exit("not ready")
        current = status["tunnels"][0]
        print("Connect to:" if code else "Code:", current["address" if code else "code"])
        print("Press Enter to stop.", flush=True)
        sys.stdin.readline()
    finally:
        tc.tc_close(instance)


if __name__ == "__main__":
    main()
