"""Écrit THIRD-PARTY-LICENSES.txt : les licences des bibliothèques distribuées
avec les exécutables. À relancer quand Cargo.lock change. Python seul."""

import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu")
NAMES = re.compile(r"(?i)^(licen[sc]e|copying|notice|unlicense|copyright|ofl|ufl)|license\.txt$")
FONTS = "epaint_default_fonts"
RULE = "=" * 78

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def packages():
    """Les paquets liés aux exécutables, hors tests et outils de compilation."""
    found = {}
    for target in TARGETS:
        metadata = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--format-version", "1",
             "--filter-platform", target], cwd=ROOT))
        by_id = {package["id"]: package for package in metadata["packages"]}
        nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
        root = metadata["resolve"]["root"]
        todo, seen = [root], set()
        while todo:
            current = todo.pop()
            if current in seen:
                continue
            seen.add(current)
            todo += [dep["pkg"] for dep in nodes[current]["deps"]
                     if any(kind["kind"] is None for kind in dep["dep_kinds"])]
        found.update((key, by_id[key]) for key in seen - {root})
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def read(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    return "\n".join(line.rstrip() for line in text.splitlines()).strip()


def main():
    everything = packages()
    texts = {}  # texte -> paquets concernés, pour ne l'écrire qu'une fois
    missing = []
    apache = None
    for package in everything:
        folder = Path(package["manifest_path"]).parent
        label = f"{package['name']} {package['version']}"
        files = [f for f in folder.iterdir() if f.is_file() and NAMES.search(f.name)]
        if package["name"] == FONTS:
            files += [f for f in (folder / "fonts").iterdir() if f.suffix == ".txt"]
        for file in sorted(files):
            text = read(file)
            texts.setdefault(text, []).append(f"{label} ({file.name})")
            if apache is None and "Apache License" in text and "END OF TERMS" in text:
                apache = text
        if not files:
            missing.append(package)

    out = [
        "Third-party software included in Tunnel-Connect",
        "",
        "Libraries used under a choice of licences are used under any of those shown.",
        "",
        *(f"  {p['name']} {p['version']} - {p['license']}" for p in everything),
    ]
    for text, users in texts.items():
        out += ["", RULE, *users, RULE, "", text]

    # Ces paquets ne livrent pas de fichier : texte type de leur licence.
    out += ["", RULE, "Packages published without a licence file", RULE]
    for p in missing:
        authors = ", ".join(p["authors"]) or f"the {p['name']} authors"
        out += ["", f"{p['name']} {p['version']} - {p['license']} - Copyright {authors}",
                f"Source: {p['repository']}"]
    licences = " ".join(p["license"] for p in missing)
    if "MIT" in licences:
        out += ["", RULE, "MIT License", RULE, "", MIT]
    if "Apache-2.0" in licences:
        out += ["", RULE, "Apache License 2.0", RULE, "", apache]
    unknown = [p["name"] for p in missing
               if not re.search(r"MIT|Apache-2.0|BSL-1.0", p["license"])]
    boost = [t for t in texts if t.startswith("Boost Software License")]
    if unknown or ("BSL-1.0" in licences and not boost):
        raise SystemExit(f"no licence text for: {unknown or 'BSL-1.0'}")

    target = ROOT / "THIRD-PARTY-LICENSES.txt"
    target.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(everything)} packages, {len(missing)} without a file, "
          f"{target.stat().st_size} bytes")


if __name__ == "__main__":
    main()
