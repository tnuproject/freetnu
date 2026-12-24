#!/usr/bin/env python3
"""Build the NVIDIA driver image for one kernel.

usage: tools/mknvidia.py --kernel KERNEL --out DIR [--work DIR] [--objects]
  KERNEL     the kernel binary the image is for
  DIR        gets nvidia.kmod, nvidia-modeset.kmod and nvidia-closed.kmod
  --objects  compile only

The source is kernel/compat/nvidia: NVIDIA's open kernel modules (MIT), whose
system independent part (src/nvidia, src/nvidia-modeset) is used as it is.
What it asks of the system (os-interface.h, nv.h, nvidia-modeset-os-interface.h)
is freetnu/*.c there, written for FreeTNU. Turing and newer GPUs only: they run NVIDIA's GSP firmware.

nvidia-closed.kmod is that layer alone. The kernel loads it with NVIDIA's binary
resource manager where the package nvidia-kernel-closed is installed.
"""
import concurrent.futures, os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import drm_sync as d, mkdrm, mkkmod

NV = os.environ.get("NVIDIA_SRC") or os.path.join(d.REPO, "kernel", "compat", "nvidia")
WARN = ["-w"]

def srcs(part):
    """SRCS and SRCS_CXX of a srcs.mk"""
    out = []
    for l in d.read(f"{NV}/src/{part}/srcs.mk").splitlines():
        m = re.match(r"(SRCS|SRCS_CXX) \+= (\S+)", l)
        if m: out.append(m[2])
    return out

def make_flags(part):
    """The -I and -D of the part's Makefile that do not depend on the target"""
    text, out = d.read(f"{NV}/src/{part}/Makefile"), []
    for l in text.splitlines():
        m = re.match(r"\s*CFLAGS \+= (-I ?|-D|-include )(.*)", l)
        if not m: continue
        v = m[2].strip().replace("$(SRC_COMMON)", "../common").replace("$(MBEDTLS_VERSION)", "3.6.2").strip('"')
        v = re.sub(r'^MBEDTLS_USER_CONFIG_FILE="?', "MBEDTLS_USER_CONFIG_FILE=", v)
        if "$(" in v: continue
        out += ["-include", v] if "include" in m[1] else [m[1].strip() + v]
    return out

def spdm(names):
    t, out = d.read(f"{NV}/src/nvidia/src/libraries/libspdm/nvidia/openspdm.mk"), []
    v = {"LIBSPDM_SOURCE_DIR": "src/libraries/libspdm", "LIBSPDM_VERSION": re.search(r"LIBSPDM_VERSION\s*:= (\S+)", t)[1]}
    for n in names: out += re.findall(rf"^\s*{n}\s*\+=\s*(\S+)", t, re.M)
    return [re.sub(r"\$[({](\w+)[)}]", lambda m: v.get(m[1], ""), x) for x in out]

def main():
    a = sys.argv[1:]
    kernel = out = None
    work, only = os.path.join(d.REPO, "build", "nvidia-obj"), False
    while a:
        x = a.pop(0)
        if x == "--kernel" and a: kernel = a.pop(0)
        elif x == "--out" and a: out = a.pop(0)
        elif x == "--work" and a: work = os.path.abspath(a.pop(0))
        elif x == "--objects": only = True
        else: print(__doc__); return 2
    if not only and (not kernel or not out): print(__doc__); return 2
    os.makedirs(work, exist_ok=True)
    version = re.search(r"NVIDIA_VERSION = (\S+)", d.read(f"{NV}/version.mk"))[1]
    base = ["-nostdlibinc" if f == "-nostdinc" else f for f in mkdrm.CFLAGS if not f.startswith("-D")] + ["-D__FreeTNU__", "-D__linux__=1", "-ffreestanding", "-std=gnu11", "-ffunction-sections", "-fdata-sections", "-fvisibility=hidden", f'-DNV_VERSION_STRING="{version}"']
    print(version, base)
    jobs, objs = [], []
    tool_time = os.path.getmtime(os.path.abspath(__file__))
    for part in ("nvidia", "nvidia-modeset"):
        flags = make_flags(part)
        extra = ["-I" + x for x in spdm(["LIBSPDM_INCLUDES"])] + ["-D" + x.strip(chr(34)) for x in spdm(["LIBSPDM_DEFINES"])] if part == "nvidia" else []
        with_spdm = set(spdm(["LIBSPDM_SOURCES"]))
        for f in srcs(part):
            obj = f"{work}/{part}_{f.replace('../', '').replace('/', '_')}.o"
            objs.append(obj)
            if not mkdrm.stale(obj, tool_time): continue
            lang = ["-x", "c++", "-std=gnu++11", "-fno-exceptions", "-fno-rtti", "-fno-operator-names", "-fno-threadsafe-statics"] if f.endswith((".cpp", ".cc")) else []
            b = [x for x in base if not (lang and x == "-std=gnu11")]
            jobs.append((f"{part}/{f}", obj, [d.CLANG, *lang, "-c", f, "-o", obj, "-MD", "-MF", obj[:-2] + ".d", *b, *flags, *(extra if f in with_spdm else []), *WARN], f"{NV}/src/{part}"))
    # the system's side, against the headers of the part it serves
    layer = [("nvidia", "", ["os.c", "nv.c", "reg.c", "spdm.c", "prim.c"], []), ("nvidia-modeset", "", ["modeset.c", "prim.c"], []),
             ("nvidia", "closed_", ["os.c", "nv.c", "reg.c", "prim.c", "closed.c"], ["-DFREETNU_CLOSED_RM", "-fvisibility=default"])]
    head = max(os.path.getmtime(f"{NV}/freetnu/kern.h"), tool_time)
    for part, kind, files, more in layer:
        for f in files:
            obj = f"{work}/{kind or part + '_'}layer_{f}.o"
            objs.append(obj)
            if not mkdrm.stale(obj, head): continue
            inc = ["-DNVRM", "-I../../kernel-open/common/inc", "-I../../kernel-open/nvidia"] if part == "nvidia" else ["-I../../kernel-open/common/inc", "-Ikapi/interface", "-Ikapi/include"]
            jobs.append((f"freetnu/{f}", obj, [d.CLANG, "-c", f"../../freetnu/{f}", "-o", obj, "-MD", "-MF", obj[:-2] + ".d", *base, *make_flags(part), *inc, *more, "-Wall", "-Werror=implicit-function-declaration", "-Wno-unused-variable"], f"{NV}/src/{part}"))
    def one(j):
        r = subprocess.run(j[2], capture_output=True, text=True, cwd=j[3])
        if r.returncode and os.path.exists(j[1]): os.unlink(j[1])
        return j[0], r.returncode, r.stderr
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(d.JOBS) as ex:
        for f, rc, err in ex.map(one, jobs):
            if rc:
                failed += 1
                if failed < 12: print(f"{f}:\n{err[:2500]}")
            elif err: print(err)
    print(f"{len(jobs)} compiled, {failed} failed, {len(objs)} in all")
    if failed: return 1
    if only: return 0
    shaders = shader_object(work)
    os.makedirs(out, exist_ok=True)
    mk = [sys.executable, os.path.join(d.REPO, "tools", "mkkmod.py"), "--kernel", kernel]
    for part, exports, more in (("nvidia", "nvidia_get_rm_ops", []), ("nvidia-modeset", "nvKmsKapiGetFunctionsTable", [shaders, "--needs", f"{out}/nvidia.kmod"])):
        lst = f"{work}/{part}.objects"
        with open(lst, "w") as f: f.write("\n".join(o for o in objs if os.path.basename(o).startswith(part + "_")))
        r = subprocess.run(mk + ["-o", f"{out}/{part}.kmod", "--exports", exports, "@" + lst] + more)
        if r.returncode: return r.returncode
        print(f"{part}.kmod: {os.path.getsize(f'{out}/{part}.kmod') >> 10} KiB")
    # the names the binary one asks for; what it gives in return (rm_*) is open until then
    names = d.read(f"{NV}/freetnu/closed.names").split()
    r = subprocess.run(mk + ["-o", f"{out}/nvidia-closed.kmod", "--exports", ",".join(["nvidia_get_rm_ops", *names]), "--later", "rm_"] + [o for o in objs if os.path.basename(o).startswith("closed_")])
    if r.returncode: return r.returncode
    print(f"nvidia-closed.kmod: {os.path.getsize(f'{out}/nvidia-closed.kmod') >> 10} KiB")
    return 0

def shader_object(work):
    """The display driver's shaders, compressed as it expects them"""
    import lzma
    text, t = "", f"{work}/shaders"
    for n in ("turing", "ampere", "hopper", "blackwell", "gb20x"):
        with open(f"{NV}/src/nvidia-modeset/src/shaders/g_{n}_shaders", "rb") as f: b = f.read()
        with open(f"{t}_{n}.xz", "wb") as f: f.write(lzma.compress(b, check=lzma.CHECK_NONE))
        text += f'\t.globl _binary_{n}_shaders_xz_start, _binary_{n}_shaders_xz_end\n\t.balign 16\n_binary_{n}_shaders_xz_start:\n\t.incbin "{t}_{n}.xz"\n_binary_{n}_shaders_xz_end:\n'
    with open(f"{t}.S", "w") as f: f.write('\t.section .rodata.shaders,"a",@progbits\n' + text + '\t.section .note.GNU-stack,"",@progbits\n')
    subprocess.run([d.CLANG, "--target=x86_64-unknown-openbsd", "-c", f"{t}.S", "-o", f"{t}.o"], check=True)
    return f"{t}.o"

if __name__ == "__main__": sys.exit(main())
