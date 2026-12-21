import struct, sys, zlib, os, math

OUT = sys.argv[1]
os.makedirs(OUT, exist_ok=True)

BLUE = (0x2A, 0xAB, 0xEE)
ORANGE = (0xE8, 0x62, 0x2C)


def sdf_round_rect(px, py, half, r):
    qx = abs(px) - (half - r)
    qy = abs(py) - (half - r)
    ax, ay = max(qx, 0.0), max(qy, 0.0)
    return math.hypot(ax, ay) + min(max(qx, qy), 0.0) - r


def in_arrow(nx, ny):
    # nx, ny in [-0.5, 0.5]; downward arrow pointing to bottom
    shaft = abs(nx) <= 0.085 and -0.30 <= ny <= 0.06
    if shaft:
        return True
    # triangle head: apex at (0, 0.30), base at ny=0.02, half width 0.24
    if 0.02 <= ny <= 0.30:
        t = (ny - 0.02) / 0.28
        return abs(nx) <= 0.24 * (1.0 - t)
    return False


def render(size):
    ss = 3
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            acc_r = acc_g = acc_b = acc_a = 0.0
            for sy in range(ss):
                for sx in range(ss):
                    fx = x + (sx + 0.5) / ss
                    fy = y + (sy + 0.5) / ss
                    nx = fx / size - 0.5
                    ny = fy / size - 0.5
                    d = sdf_round_rect(nx, ny, 0.5, 0.23)
                    cov = min(max(0.5 - d * size, 0.0), 1.0)
                    if cov <= 0:
                        continue
                    t = min(max((nx + ny + 1.0) / 2.0, 0.0), 1.0)
                    # smooth gradient with slight bias to orange
                    t = t * t * (3 - 2 * t)
                    r = BLUE[0] + (ORANGE[0] - BLUE[0]) * t
                    g = BLUE[1] + (ORANGE[1] - BLUE[1]) * t
                    b = BLUE[2] + (ORANGE[2] - BLUE[2]) * t
                    if in_arrow(nx, ny):
                        a = 0.115  # soften white glyph opacity
                        r = r * (1 - a) + 255 * a
                        g = g * (1 - a) + 255 * a
                        b = b * (1 - a) + 255 * a
                    acc_r += r * cov
                    acc_g += g * cov
                    acc_b += b * cov
                    acc_a += cov
            n = ss * ss
            a = acc_a / n
            if a <= 0:
                row += b"\x00\x00\x00\x00"
            else:
                row += bytes([
                    int(acc_r / acc_a + 0.5),
                    int(acc_g / acc_a + 0.5),
                    int(acc_b / acc_a + 0.5),
                    int(a * 255 + 0.5),
                ])
        rows.append(bytes(row))
    return rows


def write_png(path, size, rows):
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    sig = b"\x89PNG\r\n\x1a\n"
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    raw = b"".join(rows)
    idat = zlib.compress(raw, 9)
    with open(path, "wb") as f:
        f.write(sig + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b""))


def write_ico(path, entries):
    # entries: list of (size, png_bytes)
    n = len(entries)
    header = struct.pack("<HHH", 0, 1, n)
    offset = 6 + 16 * n
    dir_entries = b""
    data = b""
    for size, png in entries:
        dim = 0 if size >= 256 else size
        dir_entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset)
        offset += len(png)
        data += png
    with open(path, "wb") as f:
        f.write(header + dir_entries + data)


def png_bytes(size, rows):
    def chunk(tag, data):
        c = struct.pack(">I", len(data)) + tag + data
        return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(b"".join(rows), 9))
        + chunk(b"IEND", b"")
    )


cache = {}
for s in (16, 32, 48, 64, 128, 256, 512):
    cache[s] = render(s)
    print("rendered", s)

write_png(os.path.join(OUT, "icon.png"), 512, cache[512])
write_png(os.path.join(OUT, "128x128@2x.png"), 256, cache[256])
write_png(os.path.join(OUT, "128x128.png"), 128, cache[128])
write_png(os.path.join(OUT, "32x32.png"), 32, cache[32])
write_ico(
    os.path.join(OUT, "icon.ico"),
    [(s, png_bytes(s, cache[s])) for s in (16, 32, 48, 64, 256)],
)
print("done ->", OUT)
