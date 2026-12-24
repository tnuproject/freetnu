#!/usr/bin/env python3
"""The graphics drivers taken from OpenBSD: copy them, build them, prove the copy.

FreeTNU's DRM core and its i915, radeon and amdgpu drivers are OpenBSD's
port of Linux's (sys/dev/pci/drm). The copy lives in
kernel/compat/bsd/dev/pci/drm, the place the files have below OpenBSD's sys/,
next to the other OpenBSD code of the kernel (tools/bsd_sync.py), and follows
the same rule: files are copies, and what FreeTNU changes is inside
`#ifdef __FreeTNU__` blocks, so that taking those out gives OpenBSD's file
back. kernel/compat/bsd/dev/pci/drm/SYNC names the commit and lists the files.

Only the files the build reads are taken, and one kind is cut down: the
register lists of AMD's chips (amd/include/asic_reg, 447 MB of #define lines,
of which the driver uses a few per cent). A pruned copy keeps every line that
is not a #define and the #define lines whose names the driver uses; SYNC
marks it `pruned`. `verify` proves the cut: every object file built from the
copy is identical, byte for byte, to the one built from OpenBSD's tree.

usage: tools/drm_sync.py COMMAND [--src DIR] [--out DIR] [GROUP...]
  DIR: OpenBSD's sys/ (default third_party/openbsd-src/sys); for build also
  the kernel's own copy of it, kernel/compat/bsd. GROUPs: core i915 radeon
  amdgpu (default: all).

  build     compile the groups from the copy (headers that are not DRM's come
            from DIR until the kernel's own OpenBSD headers are complete).
            Prints files compiled / total per group and the size of the code.
            --from-src: compile OpenBSD's tree instead of the copy
            --cflags "FLAGS": more compiler flags, e.g. "-D__FreeTNU__"
  symbols   after build: the kernel functions and variables each group
            needs from outside the DRM code (one name per line)
  headers   after build: OpenBSD's headers outside dev/pci/drm that the
            groups read, as paths below sys/ (the list for
            `tools/bsd_sync.py add`)
  pull      copy what the groups need from DIR (new and unchanged files;
            files with FreeTNU blocks are left alone), prune the register
            lists, write SYNC. Ends with verify
  verify    build from DIR and from the copy; exit 1 unless all objects of
            files without FreeTNU blocks are identical
  check     every file of SYNC exists and still is OpenBSD's outside FreeTNU
            blocks (pruned: a subset of its lines). Exit 1 on drift
  changes   the files with FreeTNU blocks and the size of the blocks
  ids       the PCI ids each driver attaches to (from the drivers' own lists)

Objects go to --out (default build/drm): build/drm/copy and build/drm/src.
Needs /usr/bin/clang (any clang that can target x86_64-unknown-openbsd).
"""
import concurrent.futures, hashlib, os, re, shutil, struct, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, ".."))
COPY = os.path.join(REPO, "kernel", "compat", "bsd", "dev", "pci", "drm")
SYNC = os.path.join(COPY, "SYNC")
DRM = "dev/pci/drm"
CLANG = os.environ.get("DRM_CC", "/usr/bin/clang")
JOBS = int(os.environ.get("DRM_JOBS", str(os.cpu_count() or 4)))
# more compiler flags for one run (--cflags "..."): not for verify, whose two
# builds must be made alike
EXTRA = []
PRUNED_NOTE = ("/* FreeTNU: this copy leaves out the register definitions that no driver file\n"
               " * uses (tools/drm_sync.py). The complete file is in OpenBSD's sys/%s. */\n")

# What config(8) would write for a kernel with these drivers: one header per
# optional device, saying how many there are.
OPT = {"drm": 1, "inteldrm": 1, "radeondrm": 1, "amdgpu": 1, "agp": 1, "intagp": 1, "acpi": 1, "pci": 1, "wsdisplay": 1,
       "ioapic": 1, "lapic": 1,
       "efifb": 0, "vga": 0, "iosf": 0, "bios": 0, "acpipwrres": 0, "ipmi": 0, "acpicpu": 0, "softraid": 0, "hibernate": 0,
       "isa": 0, "pckbc": 0, "xen": 0, "hyperv": 0, "pvbus": 0, "vmm": 0, "mpbios": 0, "ksyms": 0, "wsmux": 0, "wskbd": 0,
       "isadma": 0, "isapnp": 0}
# amdgpu.h and radeondrm.h are the drivers' own headers, not counts
NO_OPT_HEADER = {"amdgpu", "radeondrm"}
CFLAGS = ["--target=x86_64-unknown-openbsd", "-O2", "-ffreestanding", "-fno-builtin", "-mcmodel=kernel", "-mno-red-zone",
          "-mno-sse2", "-mno-sse", "-mno-3dnow", "-mno-mmx", "-msoft-float", "-fno-omit-frame-pointer", "-fno-stack-protector",
          "-fno-pie", "-D_KERNEL", "-DMULTIPROCESSOR", "-DDIAGNOSTIC", "-D__amd64__", "-DSUSPEND", "-DHIBERNATE",
          # i915's Makefile on Linux defines it; the shared headers test it
          "-DI915", "-Wno-everything", "-ferror-limit=0", "-nostdinc"]
GROUPS = {"core": {"drm", "ttm", "drm_sched"}, "i915": {"inteldrm"}, "radeon": {"radeondrm"}, "amdgpu": {"amdgpu"}}
# attributes that are true in the conditions of files.drm
# (`bios` marks the files of amdgpu that exist for x86 only: the display
# code that computes in floating point)
ENABLED = {"drm", "agp", "ttm", "drm_sched", "acpi", "bios", "inteldrm", "radeondrm", "amdgpu"}


def read(p):
    with open(p, encoding="latin-1") as f: return f.read()

def write(p, text):
    """(A file that says this already keeps its date: nothing is built again.)"""
    if os.path.exists(p) and read(p) == text: return
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="latin-1") as f: f.write(text)

def sync_read():
    """(commit, {path below dev/pci/drm: 'copy' | 'pruned'})"""
    commit, files = None, {}
    if not os.path.exists(SYNC): return None, {}
    for line in read(SYNC).splitlines():
        if line.startswith("# commit"): commit = line.split()[2]
        if not line.strip() or line.startswith("#"): continue
        p = line.split()
        files[p[0]] = p[1] if len(p) > 1 else "copy"
    return commit, files

def sync_write(commit, files):
    out = ["# OpenBSD's sys/dev/pci/drm in kernel/compat/bsd/dev/pci/drm, by tools/drm_sync.py (read its docstring).",
           f"# commit {commit} of https://github.com/openbsd/src",
           "# One path below sys/dev/pci/drm per line; `pruned`: a register list cut down to the names in use."]
    out += [p if k == "copy" else f"{p} {k}" for p, k in sorted(files.items())]
    write(SYNC, "\n".join(out) + "\n")

def strip_freetnu(text):
    """The file without FreeTNU's branches: what OpenBSD's file must be
    (the same rule as tools/bsd_sync.py)."""
    out, stack = [], []
    for line in text.split("\n"):
        s = line.strip()
        d = re.match(r"#\s*(ifdef|ifndef|if|else|elif|endif)\b\s*(.*)", s)
        top = stack[-1] if stack else None
        if d and d.group(1) in ("ifdef", "ifndef") and d.group(2).split()[:1] == ["__FreeTNU__"] and not (top and top[2]):
            stack.append([True, d.group(1) == "ifndef", 0]); continue
        if top:
            if d and d.group(1) in ("if", "ifdef", "ifndef"): top[2] += 1
            elif d and d.group(1) == "endif":
                if top[2] == 0: stack.pop(); continue
                top[2] -= 1
            elif d and d.group(1) == "else" and top[2] == 0: top[1] = not top[1]; continue
            if not top[1]: continue
        out.append(line)
    return "\n".join(out)

def patched(text): return re.search(r"^#\s*ifn?def\s+__FreeTNU__", text, re.M) is not None


# ---------------------------------------------------------------- the file lists

def file_list(src, drmroot):
    """{group: [path below sys/]} from files.drm, as config(8) would choose."""
    out = {g: [] for g in GROUPS}
    listed = read(os.path.join(drmroot, "files.drm"))
    for line in listed.splitlines():
        m = re.match(r"file\s+(\S+)\s+(.*)", line)
        if not m: continue
        attrs = set(re.findall(r"[a-z_0-9]+", m.group(2).split("#")[0])) - {"needs", "flag", "count"}
        if not attrs <= ENABLED: continue
        # a file of the core that only one driver needs belongs to the driver
        for g in ("i915", "radeon", "amdgpu", "core"):
            if attrs & GROUPS[g]: out[g].append(m.group(1)); break
    # two files of amdgpu are named in files.drm for chips OpenBSD does not
    # build (their attribute is never set); drm_drv.c is in conf/files
    out["core"].append(f"{DRM}/drm_drv.c")
    # OpenBSD has it and does not build it yet: for the drivers of Linux
    # that it does not have (tools/linux_sync.py)
    out["core"].append(f"{DRM}/drm_gpuvm.c")
    return out

BUILD = os.path.join(COPY, "BUILD")

def makefile_facts(src):
    """What OpenBSD's Makefile for amd64 says about the DRM files: the
    include directories below dev/pci/drm, and the files it compiles with
    SSE (AMD's display mode calculations use floating point, inside
    kernel_fpu_begin/end)."""
    mk = read(os.path.join(src, "arch/amd64/conf/Makefile.amd64"))
    inc = [i[len("/" + DRM) + 1:] for i in re.findall(r"-I\$S(\S*)", mk) if i.startswith("/" + DRM + "/")]
    hard = sorted(set(re.findall(r"^\S+\.o: \$S/(\S+\.c)\n\t\$\{NORMAL_C\} \$\{HARDFLOAT_CFLAGS\}", mk, re.M)))
    return list(dict.fromkeys(inc)), hard

def build_facts(src):
    """The same from the copy's BUILD file (written by pull), so that a build
    needs nothing of OpenBSD's tree but headers."""
    if os.path.exists(os.path.join(src, "arch/amd64/conf/Makefile.amd64")): return makefile_facts(src)
    inc, hard = [], []
    for line in read(BUILD).splitlines():
        p = line.split()
        if len(p) == 2 and p[0] == "include": inc.append(p[1])
        if len(p) == 2 and p[0] == "sse": hard.append(p[1])
    return inc, hard

def hardfloat(src): return set(build_facts(src)[1])

def include_flags(src, drmroot, out):
    # <x.h> of DRM first, then the kernel's: sys/ of OpenBSD, or the
    # kernel's own copy of it (kernel/compat/bsd), which has machine/ in it
    return [f"-I{out}/opt", f"-I{out}/inc"] + [f"-I{drmroot}/{i}" for i in build_facts(src)[0]] + [f"-I{src}", f"-I{src}/arch"]

def prepare(src, drmroot, out):
    os.makedirs(f"{out}/opt", exist_ok=True)
    for name, n in OPT.items():
        if name in NO_OPT_HEADER: continue
        write(f"{out}/opt/{name}.h", f"#define N{name.upper()} {n}\n")
    write(f"{out}/opt/rasops_glue.h", "#define NRASOPS_ROTATION 0\n#define NRASOPS_BSWAP 0\n")
    # <machine/x.h> and <amd64/x.h>, and <dev/pci/drm/x.h> from the tree
    # that is being compiled
    os.makedirs(f"{out}/inc/dev/pci", exist_ok=True)
    machine = f"{src}/machine" if os.path.isdir(f"{src}/machine") else f"{src}/arch/amd64/include"
    for link, to in (("machine", machine), ("amd64", machine), ("dev/pci/drm", drmroot)):
        p = f"{out}/inc/{link}"
        if os.path.islink(p): os.unlink(p)
        os.symlink(to, p)


# ---------------------------------------------------------------- compiling

def obj_name(out, f): return f"{out}/obj/{f[len(DRM) + 1:].replace('/', '_')[:-2]}.o"

def compile_all(src, drmroot, out, files, hard):
    """Compile `files` (paths below sys/). Returns {file: stderr} of failures."""
    prepare(src, drmroot, out)
    os.makedirs(f"{out}/obj", exist_ok=True)
    inc = include_flags(src, drmroot, out)
    def one(f):
        obj = obj_name(out, f)
        # the same names in both trees, so that objects can be compared
        cmd = [CLANG, "-c", os.path.join(drmroot, f[len(DRM) + 1:]), "-o", obj, "-MD", "-MF", obj[:-2] + ".d",
               f"-ffile-prefix-map={drmroot}=drm", f"-ffile-prefix-map={src}=sys"] + CFLAGS + inc
        if f in hard: cmd += ["-msse", "-msse2"]
        cmd += EXTRA
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode != 0 and os.path.exists(obj): os.unlink(obj)
        return f, r.returncode, r.stderr
    bad = {}
    with concurrent.futures.ThreadPoolExecutor(JOBS) as ex:
        for f, rc, err in ex.map(one, files):
            if rc != 0: bad[f] = err
    return bad

def deps(out, files, drmroot):
    """The DRM files the compiled `files` read, as paths below dev/pci/drm."""
    found = set()
    root = os.path.realpath(drmroot) + "/"
    for f in files:
        d = obj_name(out, f)[:-2] + ".d"
        if not os.path.exists(d): continue
        for w in read(d).replace("\\\n", " ").split()[1:]:
            w = os.path.realpath(w)
            if w.startswith(root): found.add(w[len(root):])
    return found

def elf_sizes(path):
    b = open(path, "rb").read()
    if b[:4] != b"\x7fELF": return [0, 0, 0, 0]
    shoff, = struct.unpack_from("<Q", b, 0x28)
    shentsize, shnum = struct.unpack_from("<HH", b, 0x3A)
    t = [0, 0, 0, 0]  # text, read-only data, data, bss
    for i in range(shnum):
        _, typ, flags, _, _, size = struct.unpack_from("<IIQQQQ", b, shoff + i * shentsize)
        if not flags & 2: continue
        t[3 if typ == 8 else 0 if flags & 4 else 2 if flags & 1 else 1] += size
    return t

def report(out, lists, bad):
    total = [0, 0]
    for g, files in lists.items():
        ok = [f for f in files if f not in bad]
        size = [0, 0, 0, 0]
        for f in ok:
            for i, v in enumerate(elf_sizes(obj_name(out, f))): size[i] += v
        total[0] += len(ok); total[1] += len(files)
        print(f"{g:7} {len(ok):4}/{len(files):<4} files   text {size[0] / 1048576:5.2f}  read-only {size[1] / 1048576:5.2f}  data {size[2] / 1048576:5.2f}  bss {size[3] / 1048576:5.2f} MiB")
    print(f"{'all':7} {total[0]:4}/{total[1]:<4} files")
    for f, err in sorted(bad.items())[:30]:
        first = [l for l in err.splitlines() if "error" in l][:1]
        print(f"  FAILED {f}: {(first[0] if first else err.strip())[-220:]}")
    if len(bad) > 30: print(f"  ... and {len(bad) - 30} more")

def nm(objs):
    und, defined = {}, set()
    for i in range(0, len(objs), 200):
        text = subprocess.run(["nm", "-g"] + objs[i:i + 200], capture_output=True, text=True).stdout
        for l in text.splitlines():
            p = l.split()
            if len(p) == 2 and p[0] == "U": und[p[1]] = und.get(p[1], 0) + 1
            elif len(p) == 3 and p[1] != "U": defined.add(p[2])
    return und, defined


# ---------------------------------------------------------------- pruning

DEFINE = re.compile(r"[ \t]*#[ \t]*define[ \t]+([A-Za-z_][A-Za-z0-9_]*)")
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")

def is_register_list(path): return "/asic_reg/" in "/" + path and path.endswith(".h")

def logical_defines(text):
    """[(name or None, text of the logical line)]: a #define with its
    continuation lines is one entry, every other line is one entry."""
    out, lines, i = [], text.split("\n"), 0
    while i < len(lines):
        m = DEFINE.match(lines[i])
        j = i
        if m:
            while lines[j].endswith("\\") and j + 1 < len(lines): j += 1
        out.append((m.group(1) if m else None, "\n".join(lines[i:j + 1])))
        i = j + 1
    return out

def prune(text, keep, path):
    parts = logical_defines(text)
    kept = [t for name, t in parts if name is None or name in keep]
    return PRUNED_NOTE % (DRM + "/" + path) + "\n".join(kept)

def is_pruned_of(ours, theirs):
    """Is `ours` OpenBSD's file with lines left out (and our note in front)?"""
    note_lines = PRUNED_NOTE.count("\n")
    mine = ours.split("\n")[note_lines:]
    it = iter(theirs.split("\n"))
    return all(any(l == t for t in it) for l in mine)


# ---------------------------------------------------------------- commands

def src_commit(src):
    r = subprocess.run(["git", "-C", src, "rev-parse", "HEAD"], capture_output=True, text=True)
    return r.stdout.strip() or "unknown"

def chosen(lists, groups):
    return {g: lists[g] for g in (groups or GROUPS)}

def cmd_build(src, out, groups, from_src=False):
    drmroot = os.path.join(src, DRM) if from_src else COPY
    out = os.path.join(out, "src" if from_src else "copy")
    lists = chosen(file_list(src, drmroot), groups)
    files = [f for fs in lists.values() for f in fs]
    bad = compile_all(src, drmroot, out, files, hardfloat(src))
    report(out, lists, bad)
    return 1 if bad else 0

def cmd_symbols(src, out, groups):
    out = os.path.join(out, "copy")
    lists = file_list(src, COPY)
    every = [obj_name(out, f) for fs in lists.values() for f in fs if os.path.exists(obj_name(out, f))]
    _, defined = nm(every)
    for g in (groups or GROUPS):
        und, _ = nm([obj_name(out, f) for f in lists[g] if os.path.exists(obj_name(out, f))])
        names = sorted(n for n in und if n not in defined)
        print(f"# {g}: {len(names)} symbols from outside the DRM code")
        for n in names: print(n)
    return 0

def cmd_headers(src, out, groups):
    out = os.path.join(out, "copy")
    lists = chosen(file_list(src, COPY), groups)
    root, found = os.path.realpath(src) + "/", set()
    for f in (f for fs in lists.values() for f in fs):
        d = obj_name(out, f)[:-2] + ".d"
        if not os.path.exists(d): continue
        for w in read(d).replace("\\\n", " ").split()[1:]:
            w = os.path.realpath(w)
            if w.startswith(root) and not w.startswith(root + DRM + "/"): found.add(w[len(root):])
    for p in sorted(found): print(p)
    return 0

def cmd_pull(src, out, groups):
    srcdrm = os.path.join(src, DRM)
    hard = hardfloat(src)
    lists = file_list(src, srcdrm)
    files = [f for fs in lists.values() for f in fs]
    print(f"compiling {len(files)} files of OpenBSD's tree to see what they read ...")
    bad = compile_all(src, srcdrm, os.path.join(out, "src"), files, hard)
    if bad:
        report(os.path.join(out, "src"), lists, bad)
        print("OpenBSD's tree does not compile here: nothing was copied"); return 1
    need = deps(os.path.join(out, "src"), files, srcdrm) | {"files.drm"}
    _, old = sync_read()
    regs = sorted(p for p in need if is_register_list(p))
    plain = sorted(need - set(regs))

    kept_local = []
    for p in plain:
        dst = os.path.join(COPY, p)
        theirs = read(os.path.join(srcdrm, p))
        if os.path.exists(dst):
            ours = read(dst)
            if ours == theirs: continue
            if patched(ours):
                kept_local.append((p, strip_freetnu(ours) == theirs)); continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        shutil.copyfile(os.path.join(srcdrm, p), dst)

    # the names in use: every identifier of the files that are not register
    # lists (macro bodies paste names together, so this is only the start)
    print(f"reading {len(plain)} files for the register names they use ...")
    keep = set()
    for p in plain: keep.update(IDENT.findall(read(os.path.join(COPY, p))))
    texts = {p: read(os.path.join(srcdrm, p)) for p in regs}
    parsed = {p: logical_defines(t) for p, t in texts.items()}
    names = {name for parts in parsed.values() for name, _ in parts if name}
    def write_pruned():
        # a kept definition can be made of other definitions
        while True:
            more = set()
            for parts in parsed.values():
                for name, t in parts:
                    if name in keep: more.update(IDENT.findall(t))
            if more <= keep: break
            keep.update(more)
        for p in regs: write(os.path.join(COPY, p), prune(texts[p], keep, p))
    write_pruned()

    # names made by pasting (mm ## reg) are not in any file as written: the
    # compiler says which ones are missing
    amd = [f for f in files if f.startswith(f"{DRM}/amd/")]
    todo, rounds = amd, 0
    while True:
        rounds += 1
        bad = compile_all(src, COPY, os.path.join(out, "copy"), todo, hard)
        if not bad: break
        missing = set()
        for err in bad.values(): missing.update(re.findall(r"use of undeclared identifier '([A-Za-z_0-9]+)'", err))
        # a name that was left out is pasted as it stands where its value
        # was meant (DCN_BASE__INST0_SEG ## mmX_BASE_IDX): the register is a
        # part of the identifier the compiler reports
        for x in list(missing):
            if x in names: continue
            for i in range(1, len(x)):
                for j in range(i + 4, len(x) + 1):
                    if x[i:j] in names: missing.add(x[i:j])
        missing = (missing & names) - keep
        print(f"  round {rounds}: {len(bad)} files need {len(missing)} more names")
        if not missing or rounds > 20:
            report(os.path.join(out, "copy"), {"amdgpu": todo}, bad)
            print("the pruned register lists do not compile and the compiler names no missing register"); return 1
        keep.update(missing)
        write_pruned()
        todo = sorted(bad)

    listed = {p: "copy" for p in plain}
    listed.update({p: "pruned" for p in regs})
    gone = sorted(set(old) - set(listed))
    for p in gone:
        # no longer read by the build; a patched file stays for a person to look at
        dst = os.path.join(COPY, p)
        if os.path.exists(dst) and not patched(read(dst)): os.unlink(dst)
    sync_write(src_commit(src), listed)
    inc, hard = makefile_facts(src)
    write(BUILD, "# From OpenBSD's arch/amd64/conf/Makefile.amd64, by tools/drm_sync.py pull: include\n# directories below dev/pci/drm, and the files compiled with -msse -msse2.\n"
          + "".join(f"include {i}\n" for i in inc) + "".join(f"sse {f}\n" for f in hard))
    full = sum(len(t) for t in texts.values())
    cut = sum(os.path.getsize(os.path.join(COPY, p)) for p in regs)
    size = sum(os.path.getsize(os.path.join(COPY, p)) for p in listed)
    print(f"{len(plain)} files copied as they are, {len(regs)} register lists cut from {full / 1048576:.0f} to {cut / 1048576:.1f} MiB; the copy is {size / 1048576:.1f} MiB")
    for p, same in kept_local: print(f"  kept, has FreeTNU blocks: {p}" + ("" if same else "   (OpenBSD's side of it CHANGED: merge by hand)"))
    for p in gone: print(f"  no longer needed: {p}")
    return cmd_verify(src, out, groups, have_src=True)

def digest(path):
    with open(path, "rb") as f: return hashlib.sha256(f.read()).hexdigest()

def cmd_verify(src, out, groups, have_src=False):
    hard = hardfloat(src)
    srcdrm = os.path.join(src, DRM)
    lists = file_list(src, srcdrm)
    files = [f for fs in lists.values() for f in fs]
    if not have_src:
        bad = compile_all(src, srcdrm, os.path.join(out, "src"), files, hard)
        if bad: report(os.path.join(out, "src"), lists, bad); return 1
    bad = compile_all(src, COPY, os.path.join(out, "copy"), files, hard)
    if bad: report(os.path.join(out, "copy"), lists, bad); return 1
    # an object can only differ where a file it was made from has FreeTNU blocks
    ours = {p for p, _ in sync_read()[1].items() if os.path.exists(os.path.join(COPY, p)) and patched(read(os.path.join(COPY, p)))}
    same = differ = local = 0
    for f in files:
        a, b = obj_name(os.path.join(out, "src"), f), obj_name(os.path.join(out, "copy"), f)
        if digest(a) == digest(b): same += 1
        elif deps(os.path.join(out, "copy"), [f], COPY) & ours: local += 1
        else:
            differ += 1
            print(f"  DIFFERS: {f}")
    print(f"verify: {same} objects identical to OpenBSD's, {local} differ because of FreeTNU blocks, {differ} differ without one")
    return 1 if differ else 0

def cmd_check(src):
    commit, files = sync_read()
    if not files: print(f"{SYNC}: no files listed"); return 1
    have = os.path.isdir(os.path.join(src, DRM))
    if have and src_commit(src) != commit: print(f"note: {src} is at {src_commit(src)[:12]}, the copy was taken at {commit[:12]}")
    n = {"same": 0, "patched": 0, "pruned": 0}
    wrong = 0
    for p, kind in sorted(files.items()):
        ours = os.path.join(COPY, p)
        if not os.path.exists(ours): print(f"  MISSING {p}"); wrong += 1; continue
        if not have: n["same"] += 1; continue
        theirs = os.path.join(src, DRM, p)
        if not os.path.exists(theirs): print(f"  GONE in OpenBSD: {p}"); wrong += 1; continue
        a, b = read(ours), read(theirs)
        if kind == "pruned":
            if is_pruned_of(a, b): n["pruned"] += 1
            else: print(f"  DRIFT {p}: not a subset of OpenBSD's lines"); wrong += 1
        elif a == b: n["same"] += 1
        elif strip_freetnu(a) == b: n["patched"] += 1
        else: print(f"  DRIFT {p}: differs outside FreeTNU blocks"); wrong += 1
    print(f"check: {n['same']} files as in OpenBSD, {n['patched']} with FreeTNU blocks, {n['pruned']} pruned register lists, {wrong} wrong" + ("" if have else f" (no OpenBSD tree at {src}: only looked for the files)"))
    return 1 if wrong else 0

def cmd_changes():
    _, files = sync_read()
    for p in sorted(files):
        f = os.path.join(COPY, p)
        if not os.path.exists(f): continue
        t = read(f)
        if patched(t): print(f"{p}: {len(t.splitlines()) - len(strip_freetnu(t).splitlines())} lines in FreeTNU blocks")
    return 0

ID_LISTS = {"i915": "i915/i915_devlist.h", "radeon": "radeon/radeon_devlist.h", "amdgpu": "amd/amdgpu/amdgpu_devlist.h"}

# Linux's xe (tools/linux_sync.py): the cards it has and i915 does not, by
# the names of its list; i915 has those of Meteor Lake and before
XE_IDS = ("DG1", "DG2", "ATS_M", "LNL", "BMG", "PTL", "WCL")

def xe_ids(drmroot):
    t = read(os.path.join(drmroot, "include/drm/intel/pciids.h")).replace("\\\n", " ")
    body = dict(re.findall(r"^#define (INTEL_\w+_IDS)\(MACRO__, \.\.\.\)(.*)$", t, re.M))
    def walk(name): return {(0x8086, int(x, 16)) for x in re.findall(r"MACRO__\(0x(\w+)", body[name])}.union(*map(walk, re.findall(r"(INTEL_\w+_IDS)\(", body[name])))
    return set().union(*(walk(f"INTEL_{n}_IDS") for n in XE_IDS))

def pci_ids(drmroot):
    """{driver: sorted [(vendor, device)]} from the lists the drivers match by."""
    out = {}
    for g, p in ID_LISTS.items():
        t = read(os.path.join(drmroot, p))
        out[g] = sorted({(int(a, 16), int(b, 16)) for a, b in re.findall(r"\{\s*0x([0-9a-fA-F]+),\s*0x([0-9a-fA-F]+)\s*\}", t)})
    out["xe"] = sorted(xe_ids(drmroot) - set(out["i915"]))
    return out

def cmd_ids(src):
    root = COPY if os.path.exists(os.path.join(COPY, ID_LISTS["i915"])) else os.path.join(src, DRM)
    for g, ids in pci_ids(root).items():
        for v, d in ids: print(f"{v:04x}:{d:04x} {g}")
    return 0

def main():
    a = sys.argv[1:]
    src, out, from_src = os.path.join(REPO, "third_party", "openbsd-src", "sys"), os.path.join(REPO, "build", "drm"), False
    pos = []
    while a:
        x = a.pop(0)
        if x == "--src" and a: src = os.path.abspath(a.pop(0))
        elif x == "--out" and a: out = os.path.abspath(a.pop(0))
        elif x == "--from-src": from_src = True
        elif x == "--cflags" and a: EXTRA.extend(a.pop(0).split())
        elif x in ("-h", "--help"): print(__doc__); return 0
        else: pos.append(x)
    if not pos: print(__doc__); return 2
    cmd, groups = pos[0], pos[1:]
    for g in groups:
        if g not in GROUPS: print(f"unknown group '{g}' (core i915 radeon amdgpu)"); return 2
    if not os.path.isdir(os.path.join(src, "sys")) and not os.path.isdir(os.path.join(src, "machine")):
        # the main checkout has the OpenBSD tree; a worktree does not
        alt = os.path.normpath(os.path.join(REPO, "..", "..", "..", "third_party", "openbsd-src", "sys"))
        if os.path.isdir(os.path.join(alt, DRM)): src = alt
    need_src = cmd in ("build", "symbols", "headers", "pull", "verify")
    if need_src and not (os.path.isdir(os.path.join(src, "arch/amd64/include")) or os.path.isdir(os.path.join(src, "machine"))):
        print(f"{src}: no OpenBSD sys/ tree there (--src DIR)"); return 2
    if cmd == "build": return cmd_build(src, out, groups, from_src)
    if cmd == "symbols": return cmd_symbols(src, out, groups)
    if cmd == "headers": return cmd_headers(src, out, groups)
    if cmd == "pull": return cmd_pull(src, out, groups)
    if cmd == "verify": return cmd_verify(src, out, groups)
    if cmd == "check": return cmd_check(src)
    if cmd == "changes": return cmd_changes()
    if cmd == "ids": return cmd_ids(src)
    print(f"unknown command '{cmd}'"); return 2

if __name__ == "__main__":
    sys.exit(main())
