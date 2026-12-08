# Usage: python3 icoinfo.py FILE.ico  -- lists the entries (size, bpp, PNG/BMP, bytes).
import struct, sys
d = open(sys.argv[1], "rb").read()
_, typ, n = struct.unpack_from("<HHH", d, 0)
for i in range(n):
    w, h, cc, _, planes, bpp, size, off = struct.unpack_from("<BBBBHHII", d, 6 + 16 * i)
    kind = "PNG" if d[off:off+8] == b"\x89PNG\r\n\x1a\n" else "BMP"
    print(f"{w or 256}x{h or 256} bpp={bpp} {kind} {size} bytes")
