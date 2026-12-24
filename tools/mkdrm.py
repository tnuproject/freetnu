#!/usr/bin/env python3
"""Build the graphics driver images for one kernel.

usage: tools/mkdrm.py --kernel KERNEL --out DIR [--work DIR] [IMAGE...]
  KERNEL   the kernel binary the images are for
  DIR      gets drm.kmod, the drivers (i915, radeon, amdgpu, bochs, xe,
           nouveau) and modules.pci, which says which card wants which
  IMAGE    only these (drm is always made)

drm.kmod is OpenBSD's port of Linux's DRM core with the glue in
kernel/compat/bsd/freetnu/drm; a driver is one image on top of it. A driver
that OpenBSD does not have comes from Linux itself (tools/linux_sync.py), and
kernel/compat/bsd/fromlinux/NAME.build says what it is made of. A file is
compiled again when it, or a header it read, is newer than its object.
"""
import concurrent.futures, os, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drm_sync as d, mkkmod

SRC = os.path.join(d.REPO, "kernel", "compat", "bsd")
GLUE = "freetnu/drm"
IMAGES = {
    "drm": (["core"], ["uvm_drm", "fd_drm", "acpi_drm", "agp_drm", "wscons_drm", "drm_freetnu"], ["dev/i2c/i2c_exec.c", "dev/i2c/i2c_bitbang.c"]),
    "i915": (["i915"], ["i915_entry"], []),
    "radeon": (["radeon"], ["radeon_entry"], []),
    "amdgpu": (["amdgpu"], ["amdgpu_entry"], []),
    "bochs": ([], ["bochs_drm"], []),
    "xe": ([], ["xe_entry", "xe_stubs", "linux_drm"], []),
    "nouveau": ([], ["nouveau_entry", "linux_drm"], []),
}
# an image is position independent, unlike OpenBSD's kernel, and has the
# hardening of the rest of the C in the kernel (kernel/build.rs)
CFLAGS = [f for f in d.CFLAGS if f not in ("-mcmodel=kernel", "-fno-pie", "-fno-stack-protector")] + [
    "-fPIC", "-D__FreeTNU__", "-D_KMOD", "-fcf-protection=none", "-fstack-protector-strong", "-fwrapv", "-fno-strict-aliasing",
    "-fno-delete-null-pointer-checks", "-fno-common", "-fno-asynchronous-unwind-tables", "-fno-unwind-tables", "-g0"]
STRICT = ["-Wall", "-Wno-unused-function", "-Wno-unused-but-set-variable", "-Wno-pointer-sign", "-Wno-address-of-packed-member", "-Werror"]

# a mistake in how a driver written for Linux meets OpenBSD's functions
STRICT_CALLS = ["-Werror=" + w for w in ("incompatible-pointer-types", "int-conversion", "implicit-function-declaration", "return-type")]

def from_linux(name):
    """What NAME.build says: files, include directories, flags to add and to
    leave out. (None: the driver is OpenBSD's or ours.)"""
    path = os.path.join(SRC, "fromlinux", name + ".build")
    if not os.path.exists(path): return None
    out = {"file": [], "include": [], "flag": [], "without": []}
    for line in d.read(path).splitlines():
        if not line or line[0] == "#": continue
        what, _, rest = line.partition(" ")
        out[what] += [rest] if what in ("file", "include") else rest.split(" ")
    return out

def stale(obj, tool_time):
    """Does the object have to be made (again)? tool_time: of what the command line comes from."""
    dep = obj[:-2] + ".d"
    if not os.path.exists(obj) or not os.path.exists(dep): return True
    t = os.path.getmtime(obj)
    if t < tool_time: return True
    for w in d.read(dep).replace("\\\n", " ").split()[1:]:
        try:
            if os.path.getmtime(w) > t: return True
        except OSError: return True
    return False

def main():
    a = sys.argv[1:]
    kernel = out = None
    work, names = os.path.join(d.REPO, "build", "drm-obj"), []
    while a:
        x = a.pop(0)
        if x == "--kernel" and a: kernel = a.pop(0)
        elif x == "--out" and a: out = a.pop(0)
        elif x == "--work" and a: work = os.path.abspath(a.pop(0))
        elif x in IMAGES: names.append(x)
        else: print(__doc__); return 2
    if not kernel or not out: print(__doc__); return 2
    names = ["drm"] + [n for n in IMAGES if n != "drm" and (not names or n in names)]
    lists, hard = d.file_list(SRC, d.COPY), d.hardfloat(SRC)
    d.prepare(SRC, d.COPY, work)
    os.makedirs(f"{work}/obj", exist_ok=True); os.makedirs(out, exist_ok=True)
    inc = d.include_flags(SRC, d.COPY, work) + [f"-I{SRC}/freetnu/include", f"-I{SRC}/{GLUE}"]
    tool_time = max(os.path.getmtime(p) for p in (os.path.abspath(__file__), d.__file__))
    jobs, objs = [], {}
    for n in names:
        groups, glue, other = IMAGES[n]
        objs[n] = []
        lx, flags, own, pre, since = from_linux(n), CFLAGS, inc, "", tool_time
        if lx:
            since = max(since, os.path.getmtime(os.path.join(SRC, "fromlinux", n + ".build")))
            # its headers come before OpenBSD's of the same name, and what
            # it shares with another driver is compiled again its way
            other, pre = lx["file"], n + "+"
            flags = [f for f in CFLAGS if f not in lx["without"]] + STRICT_CALLS + lx["flag"]
            own = [f"-I{SRC}/{i}" for i in lx["include"]] + [i for i in inc if not i.endswith("/i915")]
        for f, extra in ([(f, []) for g in groups for f in lists[g]] + [(f"{GLUE}/{g}.c", STRICT) for g in glue] + [(f, []) for f in other]):
            obj = d.obj_name(work, f) if f.startswith(d.DRM + "/") and not lx else f"{work}/obj/{pre}{f.replace('/', '_')[:-2]}.o"
            objs[n].append(obj)
            if not stale(obj, since): continue
            path = os.path.join(d.COPY, f[len(d.DRM) + 1:]) if f.startswith(d.DRM + "/") else os.path.join(SRC, f)
            jobs.append((f, obj, [d.CLANG, "-c", path, "-o", obj, "-MD", "-MF", obj[:-2] + ".d", f"-ffile-prefix-map={d.COPY}=drm",
                                  f"-ffile-prefix-map={SRC}=sys"] + flags + own + (["-msse", "-msse2"] if f in hard else []) + extra))
    def one(j):
        r = subprocess.run(j[2], capture_output=True, text=True)
        if r.returncode and os.path.exists(j[1]): os.unlink(j[1])
        return j[0], r.returncode, r.stderr
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(d.JOBS) as ex:
        for f, rc, err in ex.map(one, jobs):
            if rc: failed += 1; print(f"{f}:\n{err}")
    print(f"{len(jobs)} compiled, {failed} failed, {sum(map(len, objs.values()))} in all")
    if failed: return 1
    for n in names:
        argv, sys.argv = sys.argv, ["mkkmod", "--kernel", kernel, "-o", f"{out}/{n}.kmod"]
        if n != "drm": sys.argv += ["--needs", f"{out}/drm.kmod"]
        sys.argv += objs[n]
        rc = mkkmod.main()
        sys.argv = argv
        if rc: return rc
        print(f"{out}/{n}.kmod: {os.path.getsize(f'{out}/{n}.kmod') // 1024} KiB")
    with open(f"{out}/modules.pci", "w") as f:
        # written by `tools/drm_sync.py ids` from the drivers' lists
        for line in d.read(f"{SRC}/{GLUE}/cards.list").splitlines():
            if line.split()[1] in names: f.write(line + "\n")
        if "bochs" in names: f.write("1234:1111 bochs\n")
    return 0

if __name__ == "__main__": sys.exit(main())
