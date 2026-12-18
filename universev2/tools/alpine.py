#!/usr/bin/env python3
"""Alpine Linux package index reader, dependency resolver and fetcher.

universev2 builds its "legacy" packages from Alpine Linux (musl, x86_64)
binaries: FreeTNU speaks the Linux x86_64 syscall ABI, so unmodified musl
programs run natively. This module resolves an Alpine package closure and
downloads the .apk files into a local cache.
"""
import hashlib, io, os, re, sys, tarfile, urllib.request

ALPINE = "v3.21"
MIRROR = os.environ.get("ALPINE_MIRROR", "https://dl-cdn.alpinelinux.org/alpine")
REPOS = ["main", "community"]
HERE = os.path.dirname(os.path.abspath(__file__))
CACHE = os.environ.get("UNIVERSE_CACHE", os.path.join(HERE, "..", ".cache"))

class Pkg:
    __slots__ = ("name", "version", "arch", "size", "isize", "desc", "url", "license", "origin", "depends", "provides", "repo", "csum")
    def __init__(self): self.depends = []; self.provides = []; self.desc = ""; self.url = ""; self.license = ""; self.origin = ""; self.csum = ""
    @property
    def filename(self): return f"{self.name}-{self.version}.apk"

def _fetch(url, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    tmp = dst + ".part"
    req = urllib.request.Request(url, headers={"User-Agent": "universev2-builder/1.0"})
    with urllib.request.urlopen(req, timeout=120) as r, open(tmp, "wb") as f:
        while True:
            b = r.read(1 << 20)
            if not b: break
            f.write(b)
    os.replace(tmp, dst)

def load_index():
    pkgs, prov = {}, {}
    for repo in REPOS:
        idx = os.path.join(CACHE, "index", repo, "APKINDEX")
        if not os.path.exists(idx):
            tgz = os.path.join(CACHE, "index", repo + ".tar.gz")
            _fetch(f"{MIRROR}/{ALPINE}/{repo}/x86_64/APKINDEX.tar.gz", tgz)
            with tarfile.open(tgz) as t: t.extractall(os.path.join(CACHE, "index", repo), filter="data")
        cur = Pkg()
        for line in open(idx, encoding="utf-8", errors="replace").read().split("\n") + [""]:
            if not line:
                if getattr(cur, "name", None) and cur.name not in pkgs:
                    cur.repo = repo; pkgs[cur.name] = cur
                    for p in cur.provides + [cur.name]:
                        prov.setdefault(re.split(r"[=<>~]", p)[0], []).append(cur.name)
                cur = Pkg(); continue
            k, _, v = line.partition(":")
            if k == "P": cur.name = v
            elif k == "V": cur.version = v
            elif k == "A": cur.arch = v
            elif k == "S": cur.size = int(v)
            elif k == "I": cur.isize = int(v)
            elif k == "T": cur.desc = v
            elif k == "U": cur.url = v
            elif k == "L": cur.license = v
            elif k == "o": cur.origin = v
            elif k == "C": cur.csum = v
            elif k == "D": cur.depends = v.split()
            elif k == "p": cur.provides = v.split()
    return pkgs, prov

def dep_name(d):
    return re.split(r"[=<>~]", d.lstrip("!"))[0]

def resolve_one(d, pkgs, prov):
    n = dep_name(d)
    if n in pkgs: return n
    c = prov.get(n)
    if not c: return None
    # prefer a provider whose name looks canonical (shortest), main repo first
    return sorted(c, key=lambda x: (pkgs[x].repo != "main", len(x)))[0]

def closure(names, pkgs, prov, skip=()):
    out, todo = [], list(names)
    seen = set()
    while todo:
        d = todo.pop(0)
        if d.startswith("!"): continue
        n = resolve_one(d, pkgs, prov)
        if n is None: raise SystemExit(f"alpine: cannot resolve '{d}'")
        if n in seen or n in skip: continue
        seen.add(n); out.append(n)
        todo += pkgs[n].depends
    return out

def direct_deps(name, pkgs, prov):
    res = []
    for d in pkgs[name].depends:
        if d.startswith("!"): continue
        n = resolve_one(d, pkgs, prov)
        if n and n != name and n not in res: res.append(n)
    return res

def fetch_apk(p):
    dst = os.path.join(CACHE, "apk", p.filename)
    if not os.path.exists(dst):
        _fetch(f"{MIRROR}/{ALPINE}/{p.repo}/x86_64/{p.filename}", dst)
    return dst

def apk_members(path):
    """Yield (TarInfo, bytes|None) for the data part of an .apk (concatenated gzip streams)."""
    import gzip, zlib
    raw = open(path, "rb").read()
    streams, pos = [], 0
    while pos < len(raw):
        d = zlib.decompressobj(31)
        streams.append(d.decompress(raw[pos:]) + d.flush())
        used = len(raw) - pos - len(d.unused_data)
        pos += used
        if used == 0: break
    data = streams[-1]  # signature, control, data
    meta = {}
    if len(streams) >= 2:
        with tarfile.open(fileobj=io.BytesIO(streams[-2])) as t:
            for m in t.getmembers():
                if m.isfile(): meta[m.name] = t.extractfile(m).read()
    out = []
    with tarfile.open(fileobj=io.BytesIO(data)) as t:
        for m in t.getmembers():
            if m.name.startswith(".") and "/" not in m.name.strip("./"): continue  # .PKGINFO etc. (old format)
            out.append((m, t.extractfile(m).read() if m.isfile() else None))
    return out, meta

if __name__ == "__main__":
    pkgs, prov = load_index()
    for n in closure(sys.argv[1:], pkgs, prov):
        p = pkgs[n]; print(f"{n:32} {p.version:16} {p.size // 1024:>8} KiB  {p.repo}")
