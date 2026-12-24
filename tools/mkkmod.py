#!/usr/bin/env python3
"""Link a driver image (NAME.kmod) for one kernel build.

An image is an ELF shared object that kernel/src/kmod.rs loads from
/lib/modules/freetnu: C objects compiled position independent, the kernel
functions they call left undefined (the loader binds them), and a note that
names the kernel the image was made for. The loader refuses an image whose
note does not match its own build id, so an image is always made from, and
shipped with, exactly one kernel binary.

usage: tools/mkkmod.py --kernel KERNEL -o OUT.kmod [--needs IMAGE.kmod]... [--cflags "..."] FILE...
  KERNEL   the kernel binary (kernel/target/x86_64-unknown-none/release/freetnu)
  FILE     .c files (compiled with the flags images need) or .o files
  --needs  an image this one is built on: its symbols may be used, and the
           loader loads it first
  --exports A,B   keep only what kmod_init and these need, and make only them
           visible (large images); FILE may be @LIST, a file that names files
  --later PREFIX   names that begin so come from an object the kernel binds the
           image to when it loads it (kmod.rs, load_object)
  --id HEX use this build id instead of KERNEL's (tests of the refusal)
  --print-cflags   the flags C files of an image must be compiled with

Needs clang and LLVM's ELF linker (ld.lld, zig's or Rust's); nothing is
downloaded.
"""
import glob, os, shutil, struct, subprocess, sys, tempfile

CLANG = os.environ.get("FREETNU_CC", "/usr/bin/clang")
def linker():
    """LLVM's ELF linker: on its own, inside zig, or the one rustup has."""
    if shutil.which("ld.lld"): return ["ld.lld"]
    zig = os.environ.get("ZIG", "zig")
    if shutil.which(zig): return [zig, "ld.lld"]
    root = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True).stdout.strip()
    for d in glob.glob(f"{root}/lib/rustlib/*/bin/rust-lld"): return [d, "-flavor", "gnu"]
    sys.exit("no ld.lld (install LLVM's lld, or zig)")
# Ring 0 code as the kernel's own C (kernel/build.rs), but for a shared
# object: -fPIC, and no code model that assumes the top 2 GiB.
CFLAGS = ["--target=x86_64-unknown-openbsd", "-c", "-O2", "-ffreestanding", "-fno-builtin", "-nostdinc", "-fPIC",
          "-mno-red-zone", "-mno-sse", "-mno-sse2", "-mno-mmx", "-mno-3dnow", "-mno-avx", "-msoft-float",
          "-fno-omit-frame-pointer", "-fno-common", "-fno-strict-aliasing", "-fwrapv", "-fno-delete-null-pointer-checks",
          "-fstack-protector-strong", "-fcf-protection=none", "-fno-asynchronous-unwind-tables", "-fno-unwind-tables", "-g0",
          "-D_KERNEL", "-DMULTIPROCESSOR", "-DDIAGNOSTIC", "-D__FreeTNU__", "-D_KMOD"]

def build_id(kernel):
    """The descriptor of the kernel's NT_GNU_BUILD_ID note."""
    b = open(kernel, "rb").read()
    if b[:4] != b"\x7fELF": sys.exit(f"{kernel}: not an ELF file")
    shoff, = struct.unpack_from("<Q", b, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", b, 0x3A)
    sec = lambda i: struct.unpack_from("<IIQQQQ", b, shoff + i * shentsize)
    stro = sec(shstrndx)[4]
    for i in range(shnum):
        name, _, _, _, off, size = sec(i)
        if b[stro + name:b.index(b"\0", stro + name)] != b".note.gnu.build-id": continue
        namesz, descsz, typ = struct.unpack_from("<III", b, off)
        if typ == 3: return b[off + 12 + (namesz + 3 & ~3):][:descsz]
    sys.exit(f"{kernel}: no build id (kernel/build.rs links with --build-id)")

def sections(b):
    """The sections of a 64-bit ELF file: {name: (bytes, link, entry size)}, the last of each name."""
    shoff, = struct.unpack_from("<Q", b, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", b, 0x3A)
    sec = [struct.unpack_from("<IIQQQQIIQQ", b, shoff + i * shentsize) for i in range(shnum)]
    stro = sec[shstrndx][4]
    name = lambda o: b[stro + o:b.index(b"\0", stro + o)].decode()
    return {name(x[0]): (b[x[4]:x[4] + x[5]] if x[1] != 8 else b"", x[6], x[9]) for x in sec}

def dynamic_symbols(path):
    """The names an image takes from others, and those it gives."""
    s = sections(open(path, "rb").read())
    if ".dynsym" not in s: return set(), set()
    sym, names = s[".dynsym"][0], s[".dynstr"][0]
    want, have = set(), set()
    for i in range(24, len(sym), 24):
        n, info, _, shndx = struct.unpack_from("<IBBH", sym, i)
        text = names[n:names.index(b"\0", n)].decode()
        if shndx: have.add(text)
        elif info >> 4 != 2: want.add(text)     # a weak one may stay open
    return want, have

def missing(out, kernel, needs):
    """What neither the kernel nor the images below gives: the loader would
    refuse the image at boot. The names the kernel gives, its table of C
    functions and those bound by name (kmod::export), are read-only data."""
    want = dynamic_symbols(out)[0]
    for n in needs: want -= dynamic_symbols(n)[1]
    text = b"".join(v[0] for k, v in sections(open(kernel, "rb").read()).items() if k.startswith((".rodata", ".ksym")))
    return sorted(w for w in want if w.encode() not in text)

def run(cmd):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0: sys.exit(f"{' '.join(cmd[:3])} ...: failed\n{r.stderr}")

def main():
    a = sys.argv[1:]
    kernel = out = ident = None
    needs, files, cflags, exports, check, later = [], [], [], None, True, None
    while a:
        x = a.pop(0)
        if x == "--kernel" and a: kernel = a.pop(0)
        elif x == "-o" and a: out = a.pop(0)
        elif x == "--needs" and a: needs.append(a.pop(0))
        elif x == "--exports" and a: exports = ["kmod_init"] + [e for e in a.pop(0).split(",") if e]
        elif x == "--later" and a: later = a.pop(0)
        elif x == "--missing-ok": check = False      # (for the test of the loader)
        elif x == "--id" and a: ident = bytes.fromhex(a.pop(0))
        elif x == "--cflags" and a: cflags += a.pop(0).split()
        elif x == "--print-cflags": print(" ".join(CFLAGS)); return 0
        elif x in ("-h", "--help"): print(__doc__); return 0
        else: files.append(x)
    if not out or not files or not (kernel or ident): print(__doc__); return 2
    ident = ident or build_id(kernel)
    name = os.path.basename(out)
    with tempfile.TemporaryDirectory() as tmp:
        objs = []
        for i, f in enumerate(files):
            if f.endswith(".o") or f.startswith("@"): objs.append(f); continue
            o = os.path.join(tmp, f"{i}.o")
            run([CLANG] + CFLAGS + ["-Wall", "-Werror"] + cflags + [f, "-o", o])
            objs.append(o)
        # the note the loader compares with the kernel's build id, and the
        # stack guard of this image: its section becomes a segment that the
        # loader fills with random bytes
        meta = os.path.join(tmp, "meta.S")
        with open(meta, "w") as f:
            f.write('\t.section .note.freetnu.kmod,"a",@note\n\t.balign 4\n'
                    f"\t.long 13, {len(ident)}, 1\n\t.asciz \"FreeTNU-kmod\"\n\t.balign 4\n"
                    + "".join(f"\t.byte {x}\n" for x in ident) + "\t.balign 4\n"
                    '\t.section .openbsd.randomdata,"a",@progbits\n\t.balign 8\n'
                    "\t.globl __guard_local\n\t.hidden __guard_local\n\t.type __guard_local,@object\n\t.size __guard_local,8\n"
                    "__guard_local:\n\t.quad 0\n"
                    '\t.section .note.GNU-stack,"",@progbits\n')
        run([CLANG, "--target=x86_64-unknown-openbsd", "-c", meta, "-o", meta[:-2] + ".o"])
        only = []
        if exports:
            with open(os.path.join(tmp, "exports.map"), "w") as f: f.write("{ global: " + " ".join(e + ";" for e in exports) + " local: *; };\n")
            only = ["--gc-sections", "--version-script", f.name] + ["--undefined=" + e for e in exports]
        # -Bsymbolic: the image's own functions are called directly;
        # -z now and relro: every address is bound at load time and the
        # table of bound addresses is read-only afterwards;
        # -z text: code that would need patching is an error here, not at load
        run(linker() + ["-shared", "-o", out, "-soname", name, "--hash-style=sysv", "-Bsymbolic", "-z", "now", "-z", "relro",
             "-z", "text", "-z", "noexecstack", "-z", "max-page-size=4096", "-z", "separate-loadable-segments", "--build-id=none",
             "-e", "kmod_init"] + only + objs + [meta[:-2] + ".o"] + needs)
        gone = missing(out, kernel, needs) if kernel and check else []
        if later: gone = [g for g in gone if not g.startswith(later)]
        if gone:
            os.unlink(out)
            sys.exit(f"{out}: the kernel does not have " + ", ".join(gone[:20]) + (f" and {len(gone) - 20} more" if len(gone) > 20 else ""))
    return 0

if __name__ == "__main__":
    sys.exit(main())
