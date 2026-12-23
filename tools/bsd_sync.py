#!/usr/bin/env python3
"""Keep the OpenBSD files in kernel/compat/bsd in step with an OpenBSD tree.

kernel/compat/bsd/SYNC names the commit they were taken at and lists them,
one path below OpenBSD's sys/ per line (`A -> B` when the copy lives at
another place: arch/amd64/include/bus.h -> machine/bus.h). The files are
copies; what FreeTNU had to change is inside `#ifdef __FreeTNU__` (or
`#ifndef __FreeTNU__` ... `#else`), so that taking the FreeTNU branches out
gives the OpenBSD file back. This script checks exactly that.

usage: tools/bsd_sync.py COMMAND [--src DIR]     (DIR: OpenBSD's sys/, default third_party/openbsd-src/sys)
  check      compare every listed file with DIR: same / patched (differs only in
             FreeTNU blocks) / DRIFT (differs elsewhere) / MISSING. Exit 1 on
             drift or a missing file. Without DIR on disk: only checks that
             the listed files exist
  pull       copy the listed files that are missing or unpatched from DIR;
             patched files are left alone and reported when OpenBSD's side
             of them changed
  add PATH.. list more files and copy them
  closure    compile every file of freetnu/gen/files.list (and the FreeTNU glue)
             for its dependencies only, and add the headers that were found in
             DIR but are not vendored yet; repeat until nothing is missing
  patches    list the patched files with the size of their FreeTNU blocks
"""
import os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
TOP = os.path.normpath(os.path.join(HERE, "..", "kernel", "compat", "bsd"))
SYNC = os.path.join(TOP, "SYNC")

def manifest():
    commit, files = None, []
    for line in open(SYNC):
        line = line.strip()
        if line.startswith("# commit"): commit = line.split()[2]
        if not line or line.startswith("#"): continue
        a, _, b = line.partition("->")
        files.append((a.strip(), (b or a).strip()))
    return commit, files

def write_manifest(commit, files):
    head = [l for l in open(SYNC) if l.startswith("#")]
    with open(SYNC, "w") as f:
        f.writelines(head)
        for a, b in sorted(set(files)): f.write(a + ("\n" if a == b else f" -> {b}\n"))

def strip_freetnu(text):
    """The file without FreeTNU's branches: what OpenBSD's file must be."""
    out, stack = [], []   # stack of [is_freetnu_block, keep_now, depth_of_inner_ifs]
    for line in text.split("\n"):
        s = line.strip()
        d = re.match(r"#\s*(ifdef|ifndef|if|else|elif|endif)\b\s*(.*)", s)
        top = stack[-1] if stack else None
        if d and d.group(1) in ("ifdef", "ifndef") and d.group(2).split()[:1] == ["__FreeTNU__"] and not (top and top[0] and top[2]):
            stack.append([True, d.group(1) == "ifndef", 0]); continue
        if top and top[0]:
            if d and d.group(1) in ("if", "ifdef", "ifndef"): top[2] += 1
            elif d and d.group(1) == "endif":
                if top[2] == 0: stack.pop(); continue
                top[2] -= 1
            elif d and d.group(1) == "else" and top[2] == 0: top[1] = not top[1]; continue
            if not top[1]: continue
        out.append(line)
    return "\n".join(out)

def read(p):
    with open(p, encoding="latin-1") as f: return f.read()

def state(src, a, b):
    ours, theirs = os.path.join(TOP, b), os.path.join(src, a)
    if not os.path.exists(ours): return "MISSING"
    if not os.path.exists(theirs): return "GONE"       # no longer in OpenBSD
    o, t = read(ours), read(theirs)
    if o == t: return "same"
    return "patched" if strip_freetnu(o) == t else "DRIFT"

def copy(src, a, b):
    dst = os.path.join(TOP, b)
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    with open(os.path.join(src, a), "rb") as f: data = f.read()
    with open(dst, "wb") as f: f.write(data)

CFLAGS = ["--target=x86_64-unknown-openbsd", "-ffreestanding", "-nostdinc", "-D_KERNEL", "-DMULTIPROCESSOR", "-DDIAGNOSTIC", "-D__FreeTNU__", "-Wno-everything", "-ferror-limit=0"]

def closure(src, commit, files):
    gen = os.path.join(TOP, "freetnu", "gen")
    listed = [l.strip() for l in open(os.path.join(gen, "files.list")) if l.strip() and l[0] not in "#-"]
    defs = [l.strip() for l in open(os.path.join(gen, "files.list")) if l.startswith("-D")]
    have = {a: b for a, b in files}
    inv = {b: a for a, b in files}
    # machine/X.h is arch/amd64/include/X.h there
    shadow = os.path.join(TOP, "freetnu", "gen", ".closure")
    os.makedirs(shadow, exist_ok=True)
    for l in ("machine", "amd64"):
        p = os.path.join(shadow, l)
        if not os.path.islink(p): os.symlink(os.path.join(src, "arch", "amd64", "include"), p)
    rounds = 0
    while True:
        rounds += 1
        new = set()
        glue = [os.path.join("freetnu", n) for n in sorted(os.listdir(os.path.join(TOP, "freetnu"))) if n.endswith(".c")]
        for c in listed + glue + [os.path.join("freetnu", "gen", "ioconf.c")]:
            path = os.path.join(TOP, c)
            if not os.path.exists(path):
                if c in have or c.startswith("freetnu"): continue
                new.add((c, c)); continue
            cmd = ["clang", "-M", "-MG", path] + CFLAGS + defs + ["-I" + os.path.join(gen, "opt"), "-I" + os.path.join(TOP, "freetnu", "include"), "-I" + TOP, "-I" + shadow, "-I" + src]
            r = subprocess.run(cmd, capture_output=True, text=True)
            for w in r.stdout.replace("\\\n", " ").split()[1:]:
                w = os.path.realpath(w) if os.path.exists(w) else w
                rs = os.path.realpath(src)
                if w.startswith(rs + os.sep):
                    a = os.path.relpath(w, rs)
                    b = "machine/" + a[len("arch/amd64/include/"):] if a.startswith("arch/amd64/include/") else a
                    if b not in inv: new.add((a, b))
                elif not os.path.isabs(w) and not os.path.exists(os.path.join(os.path.dirname(path), w)):
                    print(f"  {c}: includes {w}, which nothing provides")
        if not new: break
        for a, b in sorted(new):
            copy(src, a, b); files.append((a, b)); inv[b] = a; have[a] = b
        print(f"closure: round {rounds}, {len(new)} files added: " + " ".join(b for _, b in sorted(new)[:12]) + (" ..." if len(new) > 12 else ""))
        if rounds > 20: break
    for l in ("machine", "amd64"): os.remove(os.path.join(shadow, l))
    os.rmdir(shadow)
    write_manifest(commit, files)

def main():
    a = sys.argv[1:]
    if not a or a[0] in ("-h", "--help"): print(__doc__); return 2
    src = os.path.normpath(os.path.join(HERE, "..", "third_party", "openbsd-src", "sys"))
    if "--src" in a: i = a.index("--src"); src = a[i + 1]; del a[i:i + 2]
    commit, files = manifest()
    cmd, args = a[0], a[1:]
    have_src = os.path.isdir(src)
    if have_src and cmd in ("check", "pull"):
        r = subprocess.run(["git", "-C", src, "rev-parse", "HEAD"], capture_output=True, text=True)
        head = r.stdout.strip()
        if head and head != commit: print(f"note: {src} is at {head[:12]}, the vendored files were taken at {commit[:12]}")
    if cmd == "check":
        if not have_src:
            miss = [b for _, b in files if not os.path.exists(os.path.join(TOP, b))]
            print(f"bsd_sync: {len(files)} files listed, {len(miss)} missing (no OpenBSD tree at {src}: contents not compared)")
            for m in miss[:20]: print("  MISSING", m)
            return 1 if miss else 0
        st = {}
        for x, y in files: st.setdefault(state(src, x, y), []).append(y)
        print("bsd_sync: " + ", ".join(f"{len(v)} {k}" for k, v in sorted(st.items())))
        for k in ("DRIFT", "MISSING", "GONE"):
            for f in st.get(k, []): print(f"  {k} {f}")
        # anything in the tree that is not listed and not ours?
        listed = {b for _, b in files}
        for root, dirs, fs in os.walk(TOP):
            rel = os.path.relpath(root, TOP)
            if rel.split(os.sep)[0] == "freetnu": dirs[:] = []; continue
            for n in fs:
                p = os.path.normpath(os.path.join(rel, n))
                if p not in listed and p not in ("SYNC", "README.md"): print(f"  UNLISTED {p}")
        return 1 if st.get("DRIFT") or st.get("MISSING") else 0
    if cmd == "pull":
        n = 0
        for x, y in files:
            s = state(src, x, y)
            ours = os.path.join(TOP, y)
            if s == "MISSING" or s == "DRIFT" and "__FreeTNU__" not in read(ours): copy(src, x, y); n += 1
            elif s == "DRIFT": print(f"  {y}: OpenBSD's file changed under a FreeTNU patch (or the patch is not in __FreeTNU__ blocks): merge by hand")
        print(f"bsd_sync: {n} files copied")
        return 0
    if cmd == "add":
        for p in args:
            x, _, y = p.partition("->")
            x, y = x.strip(), (y or x).strip()
            if x.startswith("arch/amd64/include/") and y == x: y = "machine/" + x[len("arch/amd64/include/"):]
            copy(src, x, y); files.append((x, y))
        write_manifest(commit, files)
        return 0
    if cmd == "closure": closure(src, commit, files); return 0
    if cmd == "patches":
        for x, y in files:
            p = os.path.join(TOP, y)
            if os.path.exists(p) and "__FreeTNU__" in read(p):
                o = read(p)
                print(f"{y}: {len(o.splitlines()) - len(strip_freetnu(o).splitlines())} lines")
        return 0
    print(__doc__); return 2

if __name__ == "__main__":
    sys.exit(main())
