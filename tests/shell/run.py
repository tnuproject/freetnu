#!/usr/bin/env python3
"""The shell against dash and bash: every case of posix.txt and bash.txt is
run by the reference shells of this machine and by tsh in a virtual machine,
and what they print must be the same.

  run.py split DIR       write DIR/NAME.sh and DIR/run.sh
  run.py expect DIR OUT  run them with the shells of this machine
  run.py compare OUT LOG the output of run.sh in a console log against OUT
"""
import os, re, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
def cases():
    for kind in ("posix", "bash", "tools", "gnu"):
        for n, part in enumerate(re.split(r"^#### ", open(f"{here}/{kind}.txt").read(), flags=re.M)[1:]):
            name, body = part.split("\n", 1)
            yield f"{kind}-{n:02}-{name.replace(' ', '-')}", body
RUN = """cd "$1"; for f in *-*.sh; do echo "== ${f%.sh}"; (mkdir -p "$2"; f=$PWD/$f; cd "$2"; case $f in *bash-*) S=bash;; *) S=sh;; esac; $S "$f" 2>&1 </dev/null; echo "=> $?"); done; echo "== end"
"""
# written by hand: the bash of macOS is 3.2
NEWER = "o\ne\no2\ne2\nz\n1\n2\nello worl Hello world HELLO WORLD\nabc aBC\n7\n=> 0\n"
def parse(t):
    r = {}
    for part in re.split(r"^== ", t.replace("\r", ""), flags=re.M)[1:]:
        name, body = part.split("\n", 1) if "\n" in part else (part, "")
        r[name.strip()] = body
    return r
cmd = sys.argv[1]
if cmd == "split":
    os.makedirs(sys.argv[2], exist_ok=True)
    for name, body in cases(): open(f"{sys.argv[2]}/{name}.sh", "w").write(body)
    open(f"{sys.argv[2]}/run.sh", "w").write(RUN)
elif cmd == "expect":
    d, out = sys.argv[2], sys.argv[3]
    b = os.path.abspath(d) + "/../shbin"; os.makedirs(b, exist_ok=True)
    for n, t in (("sh", "/bin/dash"), ("bash", os.environ.get("BASH_REF", "/bin/bash"))):
        if not os.path.lexists(f"{b}/{n}"): os.symlink(t, f"{b}/{n}")
    r = subprocess.run(["/bin/dash", f"{d}/run.sh", os.path.abspath(d), os.path.abspath(d) + "/../shtmp"], env={"PATH": b + ":/usr/bin:/bin:/usr/sbin:/sbin", "HOME": "/", "LC_ALL": "C"}, capture_output=True)
    open(out, "wb").write(r.stdout)
elif cmd == "compare":
    want, got = parse(open(sys.argv[2], errors="replace").read()), parse(open(sys.argv[3], errors="replace").read())
    for name, body in cases():
        # gnu.txt: "#> " lines are what is expected, written by hand
        if name.startswith("gnu"): want[name] = "".join(l[3:] + "\n" for l in body.split("\n") if l.startswith("#> ")) + "=> 0\n"
    want = {k: NEWER if "newer" in k else v for k, v in want.items()}
    bad = 0
    for name, body in cases():
        w, g = want.get(name), got.get(name)
        if w == g: continue
        bad += 1
        print(f"---- {name}")
        if g is None: print("   not run"); continue
        import difflib
        print("\n".join(l for l in difflib.unified_diff(w.splitlines(), g.splitlines(), "reference", "tsh", lineterm="", n=1) if not l.startswith(("---", "+++", "@@"))))
    print(f"shell: {len(want) - 1 - bad} of {len(want) - 1} cases as in the reference")
    sys.exit(bad > 0)
