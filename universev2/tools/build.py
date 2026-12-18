#!/usr/bin/env python3
"""universev2 repository builder.

    tools/build.py [--only pkg,...] [--no-alpine] [--out DIR]

* ports every Alpine Linux package listed in packages.list (plus its whole
  dependency closure) to .tpkg: FreeTNU runs unmodified musl/Linux x86_64
  binaries through its Linux-compatible syscall ABI;
* builds the native recipes in recipes/<name>/recipe.py;
* writes the package index (Packages), signs it with Ed25519 (Packages.sig)
  and copies both to dists/stable/ (committed to git), while the .tpkg files
  go to out/<release-tag>/ to be uploaded as GitHub Release assets.
"""
import argparse, gzip, hashlib, importlib.util, io, os, re, shutil, sys, tarfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import alpine, ed25519

RELEASE_TAG = "stable-x86_64"
SUITE = "stable"
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "1765065600"))
FREETNU = os.path.abspath(os.path.join(ROOT, ".."))
USERLAND_BIN = os.environ.get("FREETNU_USERLAND", os.path.join(FREETNU, "userland/target/x86_64-unknown-none/release"))

def asset_name(name, version):
    """GitHub rewrites unusual characters in asset names: keep them safe."""
    return re.sub(r"[^A-Za-z0-9._-]", "_", f"{name}_{version}_x86_64.tpkg")

def section_of(p):
    o = (p.origin or p.name).lower()
    if p.name.endswith("-doc"): return "doc"
    if p.name.endswith("-dev"): return "devel"
    if o.startswith(("xorg", "xf86", "lib x", "mesa", "libx", "xcb", "font-", "xkeyboard", "pixman")): return "x11"
    if o.startswith(("python", "py3-")): return "python"
    if o in ("gcc", "binutils", "musl", "make", "cmake", "clang", "llvm", "git", "pkgconf"): return "devel"
    if p.name.endswith("-libs") or p.name.startswith("lib"): return "libs"
    return "universe/" + p.repo

def stanza(m):
    return "".join(f"{k}: {v}\n" for k, v in m.items() if v not in (None, ""))

class Builder:
    def __init__(self, out):
        self.out = out
        self.assets = os.path.join(out, RELEASE_TAG)
        os.makedirs(self.assets, exist_ok=True)
        self.index = {}

    def write_tpkg(self, meta, files, scripts=None):
        """files: list of dicts {path, type: file|dir|symlink|hardlink, data, mode, link}"""
        buf = io.BytesIO()
        raw = io.BytesIO()
        with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as t:
            def add(name, ty, data=b"", mode=0o644, link=""):
                ti = tarfile.TarInfo(name); ti.mtime = EPOCH; ti.uid = ti.gid = 0; ti.uname = ti.gname = "root"; ti.mode = mode
                if ty == "dir": ti.type = tarfile.DIRTYPE; t.addfile(ti); return
                if ty == "symlink": ti.type = tarfile.SYMTYPE; ti.linkname = link; t.addfile(ti); return
                if ty == "hardlink": ti.type = tarfile.LNKTYPE; ti.linkname = link; t.addfile(ti); return
                ti.size = len(data); t.addfile(ti, io.BytesIO(data))
            add("TPKG/", "dir", mode=0o755)
            add("TPKG/manifest", "file", stanza(meta).encode())
            for k, v in (scripts or {}).items(): add(f"TPKG/{k}", "file", v.encode() if isinstance(v, str) else v, 0o755)
            data_of = {}
            for f in files:
                path = "files/" + f["path"].lstrip("/")
                ty = f.get("type", "file")
                try:
                    if ty == "hardlink":
                        target = "files/" + f["link"].lstrip("/")
                        if target in data_of: add(path, "file", data_of[target][0], data_of[target][1])
                        continue
                    add(path + ("/" if ty == "dir" else ""), ty, f.get("data", b""), f.get("mode", 0o644), f.get("link", ""))
                    if ty == "file": data_of[path] = (f.get("data", b""), f.get("mode", 0o644))
                except ValueError as e:
                    print(f"  warning: {meta['Package']}: skipping {path}: {e}")
        with gzip.GzipFile(fileobj=buf, mode="wb", compresslevel=6, mtime=EPOCH) as g:
            g.write(raw.getvalue())
        data = buf.getvalue()
        fn = asset_name(meta["Package"], meta["Version"])
        with open(os.path.join(self.assets, fn), "wb") as f: f.write(data)
        isize = sum(len(f.get("data", b"")) for f in files)
        meta = dict(meta)
        meta.setdefault("Installed-Size", str(isize // 1024 + 1))
        meta.update({"Size": str(len(data)), "SHA256": hashlib.sha256(data).hexdigest(), "Filename": f"{RELEASE_TAG}/{fn}"})
        self.index[meta["Package"]] = meta
        with open(os.path.join(self.assets, fn + ".meta"), "w") as f: f.write(repr(meta))
        return meta

    # --------------------------------------------------------------- Alpine
    def port_alpine(self, roots, only=None):
        pkgs, prov = alpine.load_index()
        names = alpine.closure(roots, pkgs, prov)
        if only: names = [n for n in names if n in only]
        total = len(names)
        for i, n in enumerate(names, 1):
            p = pkgs[n]
            fn = asset_name(n, p.version)
            if os.path.exists(os.path.join(self.assets, fn)) and os.path.exists(os.path.join(self.assets, fn + ".meta")):
                self.index[n] = eval(open(os.path.join(self.assets, fn + ".meta")).read())
                continue
            print(f"[{i}/{total}] {n} {p.version}", flush=True)
            apk = alpine.fetch_apk(p)
            members, ctrl = alpine.apk_members(apk)
            files = []
            for m, data in members:
                name = m.name.lstrip("./")
                if not name: continue
                if m.isdir(): files.append({"path": name, "type": "dir", "mode": m.mode & 0o7777})
                elif m.issym(): files.append({"path": name, "type": "symlink", "link": m.linkname, "mode": 0o777})
                elif m.islnk(): files.append({"path": name, "type": "hardlink", "link": m.linkname.lstrip("./")})
                elif m.isfile(): files.append({"path": name, "type": "file", "data": data, "mode": m.mode & 0o7777})
            deps = [d for d in alpine.direct_deps(n, pkgs, prov)]
            meta = {
                "Package": n, "Version": p.version, "Type": "legacy", "Architecture": "x86_64", "Section": section_of(p),
                "Depends": ", ".join(deps), "Description": p.desc, "Homepage": p.url, "License": p.license,
                "Origin": f"alpine/{ALPINE_TAG}/{p.repo}/{p.origin or n}",
            }
            self.write_tpkg(meta, files)

    # --------------------------------------------------------------- recipes
    def recipes(self, only=None):
        rdir = os.path.join(ROOT, "recipes")
        for name in sorted(os.listdir(rdir)):
            path = os.path.join(rdir, name, "recipe.py")
            if not os.path.exists(path) or (only and name not in only): continue
            spec = importlib.util.spec_from_file_location(f"recipe_{name}", path)
            mod = importlib.util.module_from_spec(spec); spec.loader.exec_module(mod)
            print(f"[recipe] {name}", flush=True)
            for pkg in mod.build(Ctx(os.path.join(rdir, name))):
                self.write_tpkg(pkg["meta"], pkg["files"], pkg.get("scripts"))

    # --------------------------------------------------------------- index
    def finish(self, key_path):
        text = "\n".join(stanza(self.index[k]) for k in sorted(self.index)).encode()
        open(os.path.join(self.out, "Packages"), "wb").write(text)
        if not os.path.exists(key_path):
            os.makedirs(os.path.dirname(key_path), exist_ok=True)
            seed, pub = ed25519.keypair()
            open(key_path, "w").write(seed.hex() + "\n"); os.chmod(key_path, 0o600)
            open(os.path.join(ROOT, "keys", "universev2.pub"), "w").write(pub.hex() + "\n")
            print(f"generated a new signing key: {key_path} (keep it secret, never commit it)")
        seed = bytes.fromhex(open(key_path).read().strip())
        sig = ed25519.sign(seed, text)
        assert ed25519.verify(ed25519.public(seed), text, sig)
        open(os.path.join(self.out, "Packages.sig"), "w").write(sig.hex() + "\n")
        dist = os.path.join(ROOT, "dists", SUITE)
        os.makedirs(dist, exist_ok=True)
        for f in ("Packages", "Packages.sig"): shutil.copyfile(os.path.join(self.out, f), os.path.join(dist, f))
        total = sum(int(m["Size"]) for m in self.index.values())
        print(f"index: {len(self.index)} packages, {total / 1048576:.1f} MiB of release assets, signed with {ed25519.public(seed).hex()[:16]}…")

ALPINE_TAG = alpine.ALPINE

class Ctx:
    """Helpers handed to recipes."""
    def __init__(self, recipe_dir):
        self.dir = recipe_dir
        self.cache = os.path.join(ROOT, ".cache")
        self.freetnu = FREETNU
        self.userland = USERLAND_BIN
    def read(self, p): return open(p, "rb").read()
    def userland_bin(self, name): return open(os.path.join(self.userland, name), "rb").read()
    def tree(self, src, dest):
        """All files below src, installed under dest."""
        out = []
        for base, dirs, files in os.walk(src):
            rel = os.path.relpath(base, src)
            d = dest if rel == "." else f"{dest}/{rel}"
            out.append({"path": d, "type": "dir", "mode": 0o755})
            for f in files:
                full = os.path.join(base, f); st = os.lstat(full)
                if os.path.islink(full): out.append({"path": f"{d}/{f}", "type": "symlink", "link": os.readlink(full)})
                else: out.append({"path": f"{d}/{f}", "data": open(full, "rb").read(), "mode": st.st_mode & 0o7777})
        return out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", help="comma separated package/recipe names")
    ap.add_argument("--no-alpine", action="store_true")
    ap.add_argument("--no-recipes", action="store_true")
    ap.add_argument("--out", default=os.path.join(ROOT, "out"))
    ap.add_argument("--key", default=os.environ.get("UNIVERSE_KEY", os.path.join(ROOT, "keys", "universev2.key")))
    a = ap.parse_args()
    only = set(a.only.split(",")) if a.only else None
    b = Builder(a.out)
    # keep packages built earlier in the index
    for f in os.listdir(b.assets):
        if f.endswith(".meta"):
            m = eval(open(os.path.join(b.assets, f)).read()); b.index[m["Package"]] = m
    if not a.no_alpine:
        roots = [l.split("#")[0].strip() for l in open(os.path.join(ROOT, "packages.list"))]
        b.port_alpine([r for r in roots if r], only)
    if not a.no_recipes: b.recipes(only)
    b.finish(a.key)

if __name__ == "__main__":
    main()
