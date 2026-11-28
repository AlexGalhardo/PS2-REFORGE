"""Builds the logo images of the site and the README from the two logos the owner picked.

Standard library only. Run with: python -I site/scripts/brand-assets.py <black-logo.png> <white-logo.png> <repo-root>

Inputs: the logo in black and the logo in white, both on a transparent background, with the same canvas size.
Outputs: logo-light.png (black, for light backgrounds) and logo-dark.png (white, for dark backgrounds) in
site/public/brand/ and docs/assets/brand/. Both versions are cut to one shared box, so they have the same size and
nothing moves when the theme changes.

The chip and anvil icons (favicon-32.png, favicon-48.png, apple-touch-icon.png and icon-512.png) are the same symbol
and do not change. This script does not need their source picture and does not write them.
"""

import struct
import sys
import zlib
from pathlib import Path

SIGNATURE = b"\x89PNG\r\n\x1a\n"
BLACK = (0x0F, 0x11, 0x13)  # The middle of the colours of the black logo, which differ by at most 4 levels.
WHITE = (0xFF, 0xFF, 0xFF)
SOLID = 128  # A pixel this opaque is part of a shape.
FULL = 240  # The inside of a shape has an alpha of about 247 to 255.

Alpha = tuple[int, int, bytearray]  # width, height, one alpha byte per pixel
Box = tuple[int, int, int, int]  # left, top, right, bottom


def read_alpha(path: Path) -> Alpha:
    data = path.read_bytes()
    if data[:8] != SIGNATURE:
        raise ValueError(f"{path.name} is not a PNG")
    pos = 8
    idat = b""
    width = height = 0
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos : pos + 8])
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, ctype, _comp, _filt, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype != 6 or interlace != 0:
                raise ValueError("only an 8-bit RGBA, non-interlaced PNG is supported")
        elif kind == b"IDAT":
            idat += body
    stride = width * 4
    raw = zlib.decompress(idat)
    out = bytearray()
    prev = bytearray(stride)
    at = 0
    for _y in range(height):
        ftype = raw[at]
        line = bytearray(raw[at + 1 : at + 1 + stride])
        at += 1 + stride
        for i in range(stride):
            a = line[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if ftype == 1:
                line[i] = (line[i] + a) & 255
            elif ftype == 2:
                line[i] = (line[i] + b) & 255
            elif ftype == 3:
                line[i] = (line[i] + ((a + b) >> 1)) & 255
            elif ftype == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 255
            elif ftype != 0:
                raise ValueError(f"bad filter {ftype}")
        prev = line
        out += line[3::4]
    return width, height, out


def clean(img: Alpha) -> Alpha:
    """Clears the faint stray pixels and fills the shapes, without moving an edge.

    A pixel stays only if it or one of its eight neighbours is part of a shape, so the soft edge stays as it is.
    """
    width, height, px = img
    out = bytearray(width * height)
    for y in range(height):
        for x in range(width):
            value = px[y * width + x]
            if value == 0:
                continue
            if value < SOLID:
                x0, x1 = max(0, x - 1), min(width, x + 2)
                rows = range(max(0, y - 1), min(height, y + 2))
                if max(max(px[r * width + x0 : r * width + x1]) for r in rows) < SOLID:
                    continue
            out[y * width + x] = 255 if value >= FULL else value
    return width, height, out


def bounds(img: Alpha) -> Box:
    width, height, px = img
    rows = [y for y in range(height) if any(px[y * width : (y + 1) * width])]
    columns = [x for x in range(width) if any(px[x::width])]
    return columns[0], rows[0], columns[-1] + 1, rows[-1] + 1


def crop(img: Alpha, box: Box) -> Alpha:
    width, _height, px = img
    left, top, right, bottom = box
    out = bytearray()
    for y in range(top, bottom):
        out += px[y * width + left : y * width + right]
    return right - left, bottom - top, out


def _weights(src: int, dst: int) -> list[list[tuple[int, float]]]:
    scale = src / dst
    table = []
    for i in range(dst):
        lo, hi = i * scale, (i + 1) * scale
        row = []
        for j in range(int(lo), min(src, int(hi) + 1)):
            cover = min(hi, j + 1) - max(lo, j)
            if cover > 0:
                row.append((j, cover / scale))
        table.append(row)
    return table


def resize(img: Alpha, new_w: int, new_h: int) -> Alpha:
    """Area average (a box filter, which suits a downscale). The colour is flat, so only the alpha is averaged."""
    width, height, px = img
    across = _weights(width, new_w)
    lines = []
    for y in range(height):
        line = px[y * width : (y + 1) * width]
        lines.append([sum(line[j] * k for j, k in row) for row in across])
    out = bytearray()
    for row in _weights(height, new_h):
        for x in range(new_w):
            out.append(min(255, round(sum(lines[j][x] * k for j, k in row))))
    return new_w, new_h, out


def write_png(path: Path, img: Alpha, rgb: tuple[int, int, int]) -> None:
    """Writes a palette PNG: every entry has the same colour, and entry N has an alpha of N. Nothing is lost."""
    width, height, px = img
    raw = b"".join(b"\x00" + bytes(px[y * width : (y + 1) * width]) for y in range(height))

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        SIGNATURE
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 3, 0, 0, 0))
        + chunk(b"PLTE", bytes(rgb) * 256)
        + chunk(b"tRNS", bytes(range(256)))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def main(black_path: str, white_path: str, root_arg: str) -> None:
    root = Path(root_arg)
    docs = root / "docs" / "assets" / "brand"
    site = root / "site" / "public" / "brand"

    black = clean(read_alpha(Path(black_path)))
    white = clean(read_alpha(Path(white_path)))
    if black[:2] != white[:2]:
        raise ValueError("the two logos must have the same canvas size")
    boxes = (bounds(black), bounds(white))
    box = (
        min(b[0] for b in boxes),
        min(b[1] for b in boxes),
        max(b[2] for b in boxes),
        max(b[3] for b in boxes),
    )
    print("black", boxes[0], "white", boxes[1], "shared", box)

    # Site: 96 px high (shown at up to 32 px). README: 960 px wide (shown at 480 px).
    for name, logo, rgb in (("logo-light.png", black, BLACK), ("logo-dark.png", white, WHITE)):
        img = crop(logo, box)
        w, h, _px = img
        for path, size in ((site / name, (round(96 * w / h), 96)), (docs / name, (960, round(960 * h / w)))):
            write_png(path, resize(img, *size), rgb)
            print(path.relative_to(root).as_posix(), size, path.stat().st_size, "bytes")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
