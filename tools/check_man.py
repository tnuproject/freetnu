#!/usr/bin/env python3
"""Consistency check of the manual (run by `make check-man`, locally and in CI).

  1. every program the image installs (the install/hardlink/symlink calls of
     tools/build_rootfs.py and the scripts below rootfs/) has a page in
     section 1 or 8, or stands in tools/man-exceptions.txt with a reason;
  2. every page is formatted by the formatter of man(1) itself
     (userland/src/roff.rs, compiled for the host): an unknown macro, an open
     list, a missing .Dd/.Dt/.Os is an error;
  3. file name, section directory, .Dt and the NAME section agree;
  4. every .Xr, every `.so` and every `name(N)` in the handbook points to a
     page that exists (or to one listed as `extern` in the exceptions file);
  5. links between handbook chapters lead to files that exist.

usage: tools/check_man.py [--root STAGED_ROOT] [-v]
  --root DIR  also require a page for every program in DIR/usr/share/freetnu/base-files
              (the staged root of `make rootfs`: build/rootfs)
Exit status 1 if anything is wrong. Needs rustc (host target) to build
build/manhost from tools/manhost.rs.
"""
import ast, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAN = os.path.join(ROOT, "rootfs/usr/share/man")
HANDBOOK = os.path.join(ROOT, "docs/handbook")
EXCEPTIONS = os.path.join(ROOT, "tools/man-exceptions.txt")
HOST = os.path.join(ROOT, "build/manhost")
BIN_DIRS = ("bin", "sbin", "usr/bin", "usr/sbin", "usr/libexec")
errors = []

def err(msg): errors.append(msg)

def build_host():
    srcs = [os.path.join(ROOT, "tools/manhost.rs"), os.path.join(ROOT, "userland/src/roff.rs")]
    if os.path.exists(HOST) and all(os.path.getmtime(HOST) >= os.path.getmtime(s) for s in srcs): return
    os.makedirs(os.path.dirname(HOST), exist_ok=True)
    r = subprocess.run(["rustc", "--edition", "2021", "-O", "-A", "dead_code", srcs[0], "-o", HOST], cwd=ROOT)
    if r.returncode != 0: sys.exit("check_man: cannot build build/manhost (rustc with the host target is needed)")

def host(*args):
    r = subprocess.run([HOST, *args], capture_output=True, text=True, cwd=ROOT)
    if r.returncode not in (0, 1): sys.exit(f"check_man: manhost {args[0]} failed: {r.stderr.strip()}")
    return r.stdout.splitlines()

def installed_programs():
    """Paths the image build installs: read from the calls in build_rootfs.py
    without running it, plus the scripts kept in rootfs/."""
    path = os.path.join(ROOT, "tools/build_rootfs.py")
    tree = ast.parse(open(path).read())
    consts = {}
    for n in tree.body:
        if isinstance(n, ast.Assign) and len(n.targets) == 1 and isinstance(n.targets[0], ast.Name):
            try: consts[n.targets[0].id] = ast.literal_eval(n.value)
            except (ValueError, SyntaxError): pass
    found = set()

    def fstr(node, env):
        """Value of f"{STAGE}/usr/bin/{n}" relative to the root, or None."""
        if not isinstance(node, ast.JoinedStr) or not node.values: return None
        out = ""
        for k, v in enumerate(node.values):
            if isinstance(v, ast.Constant): out += str(v.value)
            elif isinstance(v, ast.FormattedValue) and isinstance(v.value, ast.Name):
                if k == 0 and v.value.id == "STAGE": continue
                if v.value.id not in env: return None
                out += env[v.value.id]
            else: return None
        return out.lstrip("/") if isinstance(node.values[0], ast.FormattedValue) and getattr(node.values[0].value, "id", "") == "STAGE" else None

    def walk(node, env):
        if isinstance(node, ast.For) and isinstance(node.target, ast.Name):
            try: values = ast.literal_eval(node.iter)
            except (ValueError, SyntaxError): values = consts.get(getattr(node.iter, "id", ""), None)
            if isinstance(values, (list, tuple)) and all(isinstance(v, str) for v in values):
                for v in values:
                    for c in node.body: walk(c, {**env, node.target.id: v})
                return
        if isinstance(node, ast.Call):
            f = node.func
            name = f.id if isinstance(f, ast.Name) else f.attr if isinstance(f, ast.Attribute) else ""
            if name in ("install", "hardlink", "symlink") and len(node.args) >= 2:
                dst = fstr(node.args[1], env)
                if dst and dst.startswith(BIN_DIRS): found.add("/" + dst)
        for c in ast.iter_child_nodes(node): walk(c, env)

    walk(tree, {})
    for d in BIN_DIRS:
        for base, _, files in os.walk(os.path.join(ROOT, "rootfs", d)):
            for f in files:
                if not f.startswith("."): found.add("/" + os.path.relpath(os.path.join(base, f), os.path.join(ROOT, "rootfs")))
    return found

def read_exceptions():
    nopage, extern = {}, set()
    if not os.path.exists(EXCEPTIONS): return nopage, extern
    for i, l in enumerate(open(EXCEPTIONS, encoding="utf-8"), 1):
        l = l.split("#", 1)[0].strip() if not l.lstrip().startswith("nopage [") else l.strip()
        if not l: continue
        w = l.split(None, 2)
        if w[0] == "nopage" and len(w) == 3: nopage[w[1]] = w[2]
        elif w[0] == "extern" and len(w) == 3 and re.fullmatch(r"[^()\s]+\([0-9a-z]+\)", w[1]): extern.add(w[1])
        else: err(f"tools/man-exceptions.txt:{i}: expected `nopage PROGRAM reason` or `extern name(N) reason`")
    return nopage, extern

def main():
    verbose = "-v" in sys.argv
    staged = sys.argv[sys.argv.index("--root") + 1] if "--root" in sys.argv else None
    build_host()
    nopage, extern = read_exceptions()

    # the pages
    pages = {}  # (name, section) -> file
    files = []
    for d in sorted(os.listdir(MAN)):
        m = re.fullmatch(r"man([0-9a-z]+)", d)
        if not m: err(f"{MAN}/{d}: not a section directory"); continue
        for f in sorted(os.listdir(os.path.join(MAN, d))):
            rel = f"{d}/{f}"
            name, _, sec = f.rpartition(".")
            if not name or sec != m.group(1): err(f"{rel}: file name does not end in .{m.group(1)}"); continue
            pages[(name, sec)] = rel
            files.append(os.path.join(MAN, rel))
    if not files: sys.exit("check_man: no pages below rootfs/usr/share/man")

    for l in host("lint", *files): err(os.path.relpath(l, MAN) if l.startswith(MAN) else l)

    names_of = {}  # page file -> names in its NAME section
    for l in host("info", *files):
        f = l.split("\t")
        rel = os.path.relpath(f[0], MAN)
        name, _, sec = os.path.basename(rel).rpartition(".")
        if f[1] == ".so":
            if not os.path.exists(os.path.join(MAN, f[2])): err(f"{rel}: .so {f[2]}: no such page")
            names_of[rel] = ("so", f[2])
            continue
        _, title, section, kind, names, desc = (f + [""] * 6)[:6]
        names = [n.strip() for n in names.split(",") if n.strip()]
        names_of[rel] = ("page", names)
        if kind != "mdoc": err(f"{rel}: not an mdoc(7) page (pages of the base system are written in mdoc)")
        if section != sec: err(f"{rel}: .Dt says section {section or '(none)'}")
        if title.lower() != name.lower(): err(f"{rel}: .Dt says {title or '(nothing)'}, the file is {name}")
        if name not in names: err(f"{rel}: NAME section does not list {name} (has: {', '.join(names) or 'nothing'})")
        if not desc: err(f"{rel}: no description in the NAME section (.Nd)")
        elif desc.endswith("."): err(f"{rel}: the .Nd description ends with a period")
    for rel, (kind, target) in names_of.items():
        if kind != "so": continue
        name = os.path.basename(rel).rpartition(".")[0]
        t = names_of.get(target)
        if t and t[0] == "page" and name not in t[1]: err(f"{rel}: {target} does not list {name} in its NAME section")

    def exists(name, sec): return (name, sec) in pages or f"{name}({sec})" in extern

    for l in host("xrefs", *files):
        f, name, sec, line = l.split("\t")
        if not exists(name, sec): err(f"{os.path.relpath(f, MAN)}:{line}: .Xr {name} {sec}: no such page")

    # coverage
    progs = installed_programs()
    if staged:
        bf = os.path.join(staged, "usr/share/freetnu/base-files")
        if not os.path.exists(bf): sys.exit(f"check_man: {bf} is missing (run make rootfs)")
        progs |= {p for p in open(bf).read().split() if p.lstrip("/").startswith(BIN_DIRS)}
    covered = 0
    for p in sorted(progs):
        n = os.path.basename(p)
        if any((n, s) in pages for s in ("1", "6", "8")): covered += 1
        elif n in nopage: pass
        else: err(f"{p}: no manual page ({n}.1 or {n}.8) and no `nopage {n}` line in tools/man-exceptions.txt")
    for n in nopage:
        if n not in {os.path.basename(p) for p in progs}: err(f"tools/man-exceptions.txt: nopage {n}: no such program is installed")
        if any((n, s) in pages for s in ("1", "6", "8")): err(f"tools/man-exceptions.txt: nopage {n}: it has a page")

    # the handbook
    chapters = 0
    if os.path.isdir(HANDBOOK):
        for f in sorted(os.listdir(HANDBOOK)):
            if not f.endswith(".md"): continue
            chapters += 1
            text = open(os.path.join(HANDBOOK, f), encoding="utf-8").read()
            for i, l in enumerate(text.splitlines(), 1):
                for name, sec in re.findall(r"`([A-Za-z0-9_.\[-]+)\(([1-9][a-z]*)\)`", l):
                    if not exists(name, sec): err(f"docs/handbook/{f}:{i}: {name}({sec}): no such page")
                for target in re.findall(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", l):
                    if re.match(r"[a-z]+:", target): continue
                    if not os.path.exists(os.path.normpath(os.path.join(HANDBOOK, target))): err(f"docs/handbook/{f}:{i}: link to {target}: no such file")

    by_sec = {}
    for (_, s) in pages: by_sec[s] = by_sec.get(s, 0) + 1
    if verbose:
        for p in sorted(progs): print(f"  {p}")
    for e in errors: print(e)
    summary = ", ".join(f"{n} in section {s}" for s, n in sorted(by_sec.items()))
    print(f"check_man: {len(pages)} pages ({summary}); {len(progs)} programs, {covered} with a page, "
          f"{len(nopage)} excepted; {chapters} handbook chapters; {len(errors)} error(s)")
    return 1 if errors else 0

if __name__ == "__main__":
    sys.exit(main())
