#!/usr/bin/env python3
"""Check the data files of profiles, server roles and applications.

usage: tools/check_editions.py [-v] [--fix-sizes]

Every package has to be in universev2 or, still to be ported, in the Alpine
release it is built from. Prints the packages somebody has to port and the
sizes (`size=`, MiB to download beyond the profile). Reads the indexes on this
machine: universev2/out/Packages and universev2/.cache/index. Exit 1: a name
exists nowhere, a conflict or a service without a unit.
"""
import os, re, sys, tarfile, io, gzip
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path[:0] = [os.path.join(ROOT, "tools"), os.path.join(ROOT, "universev2", "tools")]
import build_rootfs as br
import alpine

os.chdir(os.path.join(ROOT, "universev2"))
idx = br.universe_index()
for f in ("main", "community"):
    if not os.path.exists(f".cache/index/{f}/APKINDEX"): sys.exit(f"universev2/.cache/index/{f}/APKINDEX is missing: run universev2/tools/build.py once")
pkgs, prov = alpine.load_index()
verbose, fix = "-v" in sys.argv, "--fix-sizes" in sys.argv
bad, port, units = 0, {}, set(f[3:-8] for f in os.listdir(f"{ROOT}/rootfs/etc/bootd/services"))

def closure(names):
    """What gets installed: from universev2 as far as possible, the rest as Alpine has it."""
    have = set(br.closure([n for n in names if n in idx], idx))
    todo = [n for n in names if n not in idx]
    if todo: have |= set(alpine.closure(todo, pkgs, prov, skip=set(idx)))
    return have | set(br.closure([n for n in have if n in idx], idx))

def size(n): return (int(idx[n]["Size"]) if n in idx else pkgs[n].size) / 1048576

def unit_of(names):
    out = set(units)
    for n in names:
        if n not in idx: continue
        d = open(os.path.join(br.UNIVERSE_OUT, idx[n]["Filename"]), "rb").read()
        with tarfile.open(fileobj=io.BytesIO(gzip.decompress(d) if d[:2] == b"\x1f\x8b" else d)) as t:
            out |= {m.name.rsplit("/", 1)[1][3:-8] for m in t.getmembers() if "/etc/bootd/services/" in m.name and m.name.endswith(".service")}
    return out

base = closure(br.BASE_PKGS)
groups = [("profile", br.PROFILES, base), ("role", br.ROLES, closure(br.BASE_PKGS + br.PROFILES["server"]["packages"])),
          ("app", br.APPS, closure(br.BASE_PKGS + br.PROFILES["desktop"]["packages"]))]
for kind, items, start in groups:
    for iid, it in items.items():
        lost = [p for p in it["packages"] if p not in idx and p not in pkgs]
        if lost: print(f"ERROR {kind} {iid}: no such package: {' '.join(lost)}"); bad += 1; continue
        full = closure(it["packages"])
        todo = sorted(n for n in full if n not in idx)
        for n in todo: port.setdefault(n, []).append(iid)
        if iid == "minimal": start = set()
        mb = round(sum(size(n) for n in full - start))
        path = f"{ROOT}/rootfs/usr/share/freetnu/{kind}s/{iid}.{kind}"
        text = open(path).read(); m = re.search(r"^size=(\d+)$", text, re.M)
        if m and abs(int(m[1]) - mb) > max(2, mb // 10):
            if fix: open(path, "w").write(text.replace(m[0], f"size={max(mb, 1)}")); print(f"{kind} {iid}: size={max(mb, 1)}")
            else: print(f"{kind} {iid}: size={m[1]}, it is {mb} MiB now (--fix-sizes)")
        svc = [w for w in re.findall(r"^services=(.*)$", text, re.M) for w in w.split()]
        known = unit_of(it["packages"])
        for s in svc:
            if s not in known and not todo: print(f"ERROR {kind} {iid}: no package has a unit {s}"); bad += 1
        for c in [w for w in re.findall(r"^conflicts=(.*)$", text, re.M) for w in w.split()]:
            if c not in items: print(f"ERROR {kind} {iid}: conflicts with unknown {c}"); bad += 1
        if verbose or todo: print(f"{kind} {iid}: {mb} MiB, {len(full - start)} packages" + (f", {len(todo)} to port: {' '.join(todo)}" if todo else ""))
print(f"\n{len(port)} packages to port" + (": " + " ".join(sorted(port)) if port else ""))
sys.exit(1 if bad else 0)
