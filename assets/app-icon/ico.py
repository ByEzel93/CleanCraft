"""Puts square PNG files (8 bits, RGBA) into one Windows icon: ico.py <icon.ico> <picture.png>...

Pictures under 256 points are kept as plain bitmaps, which every part of Windows can read."""
import struct
import sys
import zlib


def pixels(png: bytes) -> tuple[int, list[bytes]]:
    """The side and the rows of a PNG."""
    at, data, side = 8, b"", 0
    while at < len(png):
        size, kind = struct.unpack(">I4s", png[at : at + 8])
        body = png[at + 8 : at + 8 + size]
        if kind == b"IHDR":
            side, height, depth, colour, _, _, laced = struct.unpack(">IIBBBBB", body)
            assert (side, depth, colour, laced) == (height, 8, 6, 0), "a square RGBA picture is needed"
        elif kind == b"IDAT":
            data += body
        at += size + 12
    raw, rows, above = zlib.decompress(data), [], bytes(side * 4)
    for y in range(side):
        start = y * (side * 4 + 1)
        how, row = raw[start], bytearray(raw[start + 1 : start + 1 + side * 4])
        for x in range(len(row)):
            left = row[x - 4] if x > 3 else 0
            corner = above[x - 4] if x > 3 else 0
            guess = left + above[x] - corner
            nearest = min((abs(guess - left), 0, left), (abs(guess - above[x]), 1, above[x]), (abs(guess - corner), 2, corner))[2]
            row[x] = (row[x] + [0, left, above[x], (left + above[x]) // 2, nearest][how]) & 255
        above = bytes(row)
        rows.append(above)
    return side, rows


def picture(png: bytes) -> tuple[int, bytes]:
    side, rows = pixels(png)
    if side >= 256:
        return side, png
    head = struct.pack("<IiiHHIIiiII", 40, side, side * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    flipped = b"".join(bytes(b for x in range(side) for b in (r[x * 4 + 2], r[x * 4 + 1], r[x * 4], r[x * 4 + 3])) for r in reversed(rows))
    # The old mask of one bit a point stays empty: the picture has its own transparency.
    return side, head + flipped + bytes((side + 31) // 32 * 4 * side)


out, *names = sys.argv[1:]
made = [picture(open(name, "rb").read()) for name in names]
place = 6 + 16 * len(made)
table = struct.pack("<HHH", 0, 1, len(made))
for side, body in made:
    table += struct.pack("<BBBBHHII", side % 256, side % 256, 0, 0, 1, 32, len(body), place)
    place += len(body)
open(out, "wb").write(table + b"".join(body for _, body in made))
