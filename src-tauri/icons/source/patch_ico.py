# Usage: python3 patch_ico.py FILE.ico 16=a.png 24=b.png ...  (in place; each PNG must match its entry size)
# Replaces chosen ICO entries with PNGs rendered from the small-size SVG variants; other entries are kept byte-for-byte.
import struct, sys
ico, repl = sys.argv[1], dict(a.split("=") for a in sys.argv[2:])  # e.g. 16=path.png
d = open(ico, "rb").read()
_, typ, n = struct.unpack_from("<HHH", d, 0)
entries = []
for i in range(n):
    w, h, cc, r, planes, bpp, size, off = struct.unpack_from("<BBBBHHII", d, 6 + 16 * i)
    data = d[off:off + size]
    px = w or 256
    if str(px) in repl:
        data = open(repl.pop(str(px)), "rb").read()
        assert data[:8] == b"\x89PNG\r\n\x1a\n"
        assert struct.unpack(">II", data[16:24]) == (px, px), "size mismatch"
    entries.append((w, h, cc, r, planes, bpp, data))
assert not repl, f"sizes not in ico: {repl}"
out = bytearray(struct.pack("<HHH", 0, typ, len(entries)))
off = 6 + 16 * len(entries)
for w, h, cc, r, planes, bpp, data in entries:
    out += struct.pack("<BBBBHHII", w, h, cc, r, planes, bpp, len(data), off)
    off += len(data)
for e in entries:
    out += e[6]
open(ico, "wb").write(out)
