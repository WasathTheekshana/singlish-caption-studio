"""Draw the app icon (icon.png, icon.ico and icon.icns in icons/) using only the standard library.

Run from the repository root:  python tools/make_icon.py
The icon is a dark rounded square with two light bars, like lines of a caption.
"""
import struct
import zlib
from pathlib import Path

SIZE = 256
RADIUS = 56
INK = (28, 27, 25)
PAPER = (246, 243, 238)
# (left, right, top, bottom) of the two caption bars
BARS = ((52, 204, 120, 148), (84, 172, 164, 192))
BAR_RADIUS = 14


def corner_distance(x, y, r):
    """Distance from the corner circle's centre when (x, y) is inside a corner, else None."""
    cx, cy = min(x, SIZE - 1 - x), min(y, SIZE - 1 - y)
    if cx < r and cy < r:
        return ((r - cx) ** 2 + (r - cy) ** 2) ** 0.5
    return None


def pixel(x, y):
    """Colour at a point of the 256 x 256 drawing. The point may lie between whole pixels."""
    d = corner_distance(x, y, RADIUS)
    if d is None:
        alpha = 255
    elif d > RADIUS + 0.5:
        return (0, 0, 0, 0)
    else:
        alpha = 255 if d <= RADIUS - 0.5 else int(255 * (RADIUS + 0.5 - d))
    for left, right, top, bottom in BARS:
        if left <= x < right and top <= y < bottom:
            ex, ey = min(x - left, right - 1 - x), min(y - top, bottom - 1 - y)
            if ex < BAR_RADIUS and ey < BAR_RADIUS and ((BAR_RADIUS - ex) ** 2 + (BAR_RADIUS - ey) ** 2) ** 0.5 > BAR_RADIUS:
                continue
            return (*PAPER, alpha)
    return (*INK, alpha)


def chunk(tag, data):
    body = tag + data
    return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)


def png_bytes(size, draw):
    rows = b"".join(b"\x00" + b"".join(bytes(draw(x, y)) for x in range(size)) for y in range(size))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def mac_png(size):
    """Mac icons leave an empty border: the square fills 824 of 1024 pixels."""
    inner = size * 824 / 1024
    border = (size - inner) / 2

    def draw(x, y):
        total = [0, 0, 0, 0]
        for dx in (0.25, 0.75):  # four samples per pixel keep the edges smooth
            for dy in (0.25, 0.75):
                u = (x + dx - border) * SIZE / inner - 0.5
                v = (y + dy - border) * SIZE / inner - 0.5
                if -0.5 <= u < SIZE - 0.5 and -0.5 <= v < SIZE - 0.5:
                    *rgb, a = pixel(u, v)
                    total = [t + c * a for t, c in zip(total, rgb)] + [total[3] + a]
        a = total[3]
        return (*(round(t / a) for t in total[:3]), round(a / 4)) if a else (0, 0, 0, 0)

    return png_bytes(size, draw)


# The sizes macOS looks for in an .icns file. Each one is stored as a PNG.
ICNS_TYPES = {
    16: (b"icp4",), 32: (b"icp5", b"ic11"), 64: (b"ic12",), 128: (b"ic07",),
    256: (b"ic08", b"ic13"), 512: (b"ic09", b"ic14"), 1024: (b"ic10",),
}


def icns_bytes():
    body = b""
    for size, types in ICNS_TYPES.items():
        png = mac_png(size)
        for kind in types:
            body += kind + struct.pack(">I", len(png) + 8) + png
    return b"icns" + struct.pack(">I", len(body) + 8) + body


def main():
    png = png_bytes(SIZE, pixel)
    out = Path(__file__).resolve().parent.parent / "icons"
    out.mkdir(exist_ok=True)
    (out / "icon.png").write_bytes(png)
    # A one-image .ico that holds the PNG as is (Windows Vista and newer read this fine).
    header = struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(png), 22)
    (out / "icon.ico").write_bytes(header + png)
    (out / "icon.icns").write_bytes(icns_bytes())
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
