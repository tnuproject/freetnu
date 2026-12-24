#!/usr/bin/env python3
"""Pack a tar file as a row of small gzip members, on every processor. Each
member says how long it is (extra field "TN", as FreeTNU's own gzip writes it),
so that the kernel can unpack any of them on its own: the live system reads its
files from the packed image as they are needed (kernel/src/fs/image.rs).

The last members (extra field "TI") hold the index: the tar file once more,
without the contents of its files. For anything else that reads the file it is
an ordinary .tar.gz: what follows the end mark of a tar file is ignored.
usage: pgzip.py IN OUT"""
import multiprocessing, os, struct, sys, zlib

PART = 256 << 10
INDEX_PART = 4 << 20

def pack(d, kind):
    c = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
    z = c.compress(d) + c.flush()
    # deflate, extra field, no time, unknown system
    return b"\x1f\x8b\x08\x04\0\0\0\0\0\xff" + struct.pack("<H4sI", 8, kind + b"\x04\0", 20 + len(z) + 8) + z + struct.pack("<II", zlib.crc32(d), len(d))

def member(job):
    path, at = job
    with open(path, "rb") as f:
        f.seek(at); return pack(f.read(PART), b"TN")

def index(path):
    """The headers of a tar file, one after the other (and the long names that
    are the contents of some); None if it is something else."""
    out, at, size = [], 0, os.path.getsize(path)
    with open(path, "rb") as f:
        while at + 512 <= size:
            f.seek(at); h = f.read(512)
            if h == bytes(512): return b"".join(out)
            if h[257:262] != b"ustar" or h[124] & 0x80: return None
            n = int(h[124:136].split(b"\0")[0].strip() or b"0", 8)
            n = (n + 511) & ~511
            out.append(h + (f.read(n) if h[156:157] in b"LK" else b""))
            at += 512 + n
    return None

def main():
    if len(sys.argv) != 3: sys.exit(__doc__.splitlines()[-1])
    src, dst = sys.argv[1:]
    jobs = [(src, at) for at in range(0, max(os.path.getsize(src), 1), PART)]
    with multiprocessing.Pool() as pool, open(dst + ".tmp", "wb") as out:
        for m in pool.imap(member, jobs, 64): out.write(m)
        ix = index(src)
        for at in range(0, len(ix or b""), INDEX_PART): out.write(pack(ix[at:at + INDEX_PART], b"TI"))
    os.replace(dst + ".tmp", dst)

if __name__ == "__main__": main()
