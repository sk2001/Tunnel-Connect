# Development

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

The [native library](library.md) is built apart:

```powershell
cargo build --release -p tunnel-connect-ffi
```

## Tests

```powershell
cargo test --workspace
```

```powershell
cargo clippy --workspace --all-targets -- -D warnings
```

## Third-party licences

After a change to `Cargo.lock`, update `THIRD-PARTY-LICENSES.txt`:

```powershell
python tools/third_party_licenses.py
```

## Publish a version

Set the version in `Cargo.toml` (`workspace.package`), then push a tag:

```powershell
git tag v2.1.2
```

```powershell
git push origin v2.1.2
```
