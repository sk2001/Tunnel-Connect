"""Écrit assets/tunnel-connect.ico (exécutables Windows) et .png (fenêtre).

Le dessin, trois arches emboîtées comme l'entrée d'un tunnel, est repris par
l'en-tête de la fenêtre (src/ui/theme.rs). Python seul.
"""

import struct
import zlib
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "assets"
ACCENT = (0x38, 0xBD, 0xF8)
INK = (0x04, 0x24, 0x3A)
SIZES = (16, 24, 32, 48, 64, 128, 256)
SAMPLES = 4  # Lissage : 4 x 4 points par pixel.

# Dans un carré de côté 1.
CORNER = 0.22
CENTRE = 0.50  # Hauteur du centre des arches.
FLOOR = 0.82  # Bas commun des arches.
ARCHES = ((0.32, INK), (0.22, ACCENT), (0.12, INK))  # Rayon, couleur.


def colour(x, y):
    """Couleur au point (x, y), ou None hors du carré arrondi."""
    cx = min(max(x, CORNER), 1 - CORNER)
    cy = min(max(y, CORNER), 1 - CORNER)
    if (x - cx) ** 2 + (y - cy) ** 2 > CORNER**2:
        return None
    found = ACCENT
    for radius, ink in ARCHES:
        round_top = (x - 0.5) ** 2 + (y - CENTRE) ** 2 <= radius**2
        legs = abs(x - 0.5) <= radius and CENTRE <= y <= FLOOR
        if round_top or legs:
            found = ink
    return found


def png(size):
    rows = bytearray()
    for py in range(size):
        rows.append(0)  # Pas de filtre PNG.
        for px in range(size):
            hits = []
            for sy in range(SAMPLES):
                for sx in range(SAMPLES):
                    c = colour((px + (sx + 0.5) / SAMPLES) / size,
                               (py + (sy + 0.5) / SAMPLES) / size)
                    if c:
                        hits.append(c)
            rgb = [round(sum(c[i] for c in hits) / len(hits)) for i in range(3)] if hits else [0, 0, 0]
            rows += bytes(rgb + [round(255 * len(hits) / SAMPLES**2)])

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))


def main():
    images = [png(size) for size in SIZES]
    offset = 6 + 16 * len(SIZES)
    directory = bytearray(struct.pack("<HHH", 0, 1, len(SIZES)))
    for size, image in zip(SIZES, images):
        side = size % 256  # 0 signifie 256.
        directory += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(image), offset)
        offset += len(image)
    ASSETS.mkdir(exist_ok=True)
    (ASSETS / "tunnel-connect.ico").write_bytes(bytes(directory) + b"".join(images))
    (ASSETS / "tunnel-connect.png").write_bytes(images[-1])


if __name__ == "__main__":
    main()
