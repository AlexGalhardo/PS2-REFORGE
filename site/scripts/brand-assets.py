"""Builds the brand images of the site and the README from the two source images the owner picked.

Standard library only (zlib and struct). Run with: python -I site/scripts/brand-assets.py <logo.png> <icon.png> <repo-root>

Inputs: a white logo on transparent (icon plus wordmark) and a picture with two icon versions side by side
(the right one, a white chip with an anvil on a dark rounded tile, is used).
Outputs: logo-light.png (dark ink, for light backgrounds) and logo-dark.png (the original white) in
docs/assets/brand/ and site/public/brand/; favicon-32.png, favicon-48.png, apple-touch-icon.png in
site/public/brand/; icon-512.png in docs/assets/brand/.
"""

import struct
import sys
import zlib
from pathlib import Path

SIGNATURE = b"\x89PNG\r\n\x1a\n"
INK = (0x14, 0x16, 0x1A)

Image = tuple[int, int, bytearray]  # width, height, RGBA bytes


def read_png(path: Path) -> Image:
    data = path.read_bytes()
    if data[:8] != SIGNATURE:
        raise ValueError(f"{path} is not a PNG")
    pos = 8
    idat = b""
    width = height = 0
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos : pos + 8])
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, ctype, _comp, _filt, interlace = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype not in (2, 6) or interlace != 0:
                raise ValueError("only 8-bit RGB or RGBA, non-interlaced PNG is supported")
        elif kind == b"IDAT":
            idat += body
    channels = 4 if ctype == 6 else 3
    stride = width * channels
    raw = zlib.decompress(idat)
    out = bytearray(width * height * 4)
    prev = bytearray(stride)
    at = 0
    for y in range(height):
        ftype = raw[at]
        line = bytearray(raw[at + 1 : at + 1 + stride])
        at += 1 + stride
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = prev[i]
            c = prev[i - channels] if i >= channels else 0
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
        for x in range(width):
            o = (y * width + x) * 4
            s = x * channels
            out[o : o + 3] = line[s : s + 3]
            out[o + 3] = line[s + 3] if channels == 4 else 255
    return width, height, out


def write_png(path: Path, img: Image) -> None:
    width, height, px = img
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw += px[y * width * 4 : (y + 1) * width * 4]

    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        SIGNATURE
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def crop(img: Image, x0: int, y0: int, x1: int, y1: int) -> Image:
    width, _h, px = img
    w, h = x1 - x0, y1 - y0
    out = bytearray(w * h * 4)
    for y in range(h):
        s = ((y0 + y) * width + x0) * 4
        out[y * w * 4 : (y + 1) * w * 4] = px[s : s + w * 4]
    return w, h, out


def alpha_bbox(img: Image, x_from: int = 0, threshold: int = 16) -> tuple[int, int, int, int]:
    width, height, px = img
    xs, ys = [], []
    for y in range(height):
        for x in range(x_from, width):
            if px[(y * width + x) * 4 + 3] > threshold:
                xs.append(x)
                ys.append(y)
    return min(xs), min(ys), max(xs) + 1, max(ys) + 1


def trim(img: Image, x_from: int = 0) -> Image:
    return crop(img, *alpha_bbox(img, x_from))


def recolor(img: Image, rgb: tuple[int, int, int]) -> Image:
    w, h, px = img
    out = bytearray(px)
    for i in range(0, len(out), 4):
        out[i : i + 3] = bytes(rgb)
    return w, h, out


def pad_square(img: Image) -> Image:
    w, h, px = img
    side = max(w, h)
    out = bytearray(side * side * 4)
    ox, oy = (side - w) // 2, (side - h) // 2
    for y in range(h):
        d = ((oy + y) * side + ox) * 4
        out[d : d + w * 4] = px[y * w * 4 : (y + 1) * w * 4]
    return side, side, out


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


def resize(img: Image, new_w: int, new_h: int) -> Image:
    """Area average on premultiplied alpha (a box filter; fine for a downscale)."""
    w, h, px = img
    pre = [0.0] * (w * h * 4)
    for i in range(0, w * h * 4, 4):
        a = px[i + 3] / 255
        pre[i] = px[i] * a
        pre[i + 1] = px[i + 1] * a
        pre[i + 2] = px[i + 2] * a
        pre[i + 3] = px[i + 3]
    wx = _weights(w, new_w)
    mid = [0.0] * (new_w * h * 4)
    for y in range(h):
        for x, row in enumerate(wx):
            for c in range(4):
                mid[(y * new_w + x) * 4 + c] = sum(pre[(y * w + j) * 4 + c] * k for j, k in row)
    wy = _weights(h, new_h)
    out = bytearray(new_w * new_h * 4)
    for y, row in enumerate(wy):
        for x in range(new_w):
            vals = [sum(mid[(j * new_w + x) * 4 + c] * k for j, k in row) for c in range(4)]
            a = vals[3]
            o = (y * new_w + x) * 4
            if a > 0:
                f = 255 / a
                out[o] = min(255, round(vals[0] * f))
                out[o + 1] = min(255, round(vals[1] * f))
                out[o + 2] = min(255, round(vals[2] * f))
            out[o + 3] = min(255, round(a))
    return new_w, new_h, out


def paint(img: Image, x0: int, y0: int, x1: int, y1: int, rgb: tuple[int, int, int]) -> None:
    w, _h, px = img
    for y in range(y0, y1):
        for x in range(x0, x1):
            o = (y * w + x) * 4
            px[o : o + 4] = bytes((*rgb, 255))


def flatten(img: Image, rgb: tuple[int, int, int]) -> Image:
    w, h, px = img
    out = bytearray(px)
    for i in range(0, len(out), 4):
        a = px[i + 3] / 255
        for c in range(3):
            out[i + c] = round(px[i + c] * a + rgb[c] * (1 - a))
        out[i + 3] = 255
    return w, h, out


def main(logo_path: str, icon_path: str, root_arg: str) -> None:
    root = Path(root_arg)
    docs = root / "docs" / "assets" / "brand"
    site = root / "site" / "public" / "brand"

    logo = trim(read_png(Path(logo_path)))
    dark = logo
    light = recolor(logo, INK)
    # README images: 960 px wide (shown at about 480 px, so sharp on high-density screens).
    # Site images: 96 px high (shown at 32 px, three times the pixels).
    for name, img in (("logo-dark.png", dark), ("logo-light.png", light)):
        w, h, _ = img
        write_png(docs / name, resize(img, 960, round(960 * h / w)))
        write_png(site / name, resize(img, round(96 * w / h), 96))

    icon = read_png(Path(icon_path))
    iw = icon[0]
    # The right half holds the white chip on a dark rounded tile; the left half is the orange variant.
    tile = trim(icon, x_from=iw // 2)
    tw, th, tpx = tile
    # Remove the small sparkle inside the chip by painting the flat dark interior over it. The interior colour
    # is sampled from a point beside the sparkle; the box was measured on the source picture.
    ox = alpha_bbox(icon, x_from=iw // 2)[0]
    oy = alpha_bbox(icon, x_from=iw // 2)[1]
    sx0, sy0, sx1, sy1 = 1548 - ox, 205 - oy, 1668 - ox, 322 - oy
    sample = (sy0 * tw + sx0 - 20) * 4
    interior = (tpx[sample], tpx[sample + 1], tpx[sample + 2])
    paint(tile, sx0, sy0, sx1, sy1, interior)
    square = pad_square(tile)
    write_png(site / "favicon-32.png", resize(square, 32, 32))
    write_png(site / "favicon-48.png", resize(square, 48, 48))
    # Apple touch icons are opaque: the tile fills the square on its own dark colour.
    corner_ink = (tpx[(th // 2 * tw + 8) * 4], tpx[(th // 2 * tw + 8) * 4 + 1], tpx[(th // 2 * tw + 8) * 4 + 2])
    full = flatten(resize(square, 180, 180), corner_ink)
    write_png(site / "apple-touch-icon.png", full)
    write_png(docs / "icon-512.png", resize(square, 512, 512))
    print("interior colour", interior, "tile", tw, th)


if __name__ == "__main__":
    if len(sys.argv) != 4:
        sys.exit(__doc__)
    main(*sys.argv[1:])
