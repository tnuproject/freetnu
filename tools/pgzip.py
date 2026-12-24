#!/usr/bin/env python3
"""Compress a file as a row of gzip members, on every processor. Each member
says how long it is (extra field "TN", as FreeTNU's own gzip writes it), so the
kernel can unpack the root image on every processor too; for any other gzip it
is an ordinary file.
usage: pgzip.py IN OUT"""
import multiprocessing, os, struct, sys, zlib

PART = 4 << 20

def member(job):
    path, at = job
    with open(path, "rb") as f:
        f.seek(at); d = f.read(PART)
    c = zlib.compressobj(6, zlib.DEFLATED, -15, 9)
    z = c.compress(d) + c.flush()
    # deflate, extra field, no time, unknown system
    return b"\x1f\x8b\x08\x04\0\0\0\0\0\xff" + struct.pack("<H4sI", 8, b"TN\x04\0", 20 + len(z) + 8) + z + struct.pack("<II", zlib.crc32(d), len(d))

def main():
    if len(sys.argv) != 3: sys.exit(__doc__.splitlines()[-1])
    src, dst = sys.argv[1:]
    jobs = [(src, at) for at in range(0, max(os.path.getsize(src), 1), PART)]
    with multiprocessing.Pool() as pool, open(dst + ".tmp", "wb") as out:
        for m in pool.imap(member, jobs): out.write(m)
    os.replace(dst + ".tmp", dst)

if __name__ == "__main__": main()
