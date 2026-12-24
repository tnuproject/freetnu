#!/usr/bin/env python3
"""Names for the addresses of a kernel panic, with KASLR.

usage: tools/ksymbolize.py KERNEL ADDRESS...
  KERNEL    kernel/target/x86_64-unknown-none/release/freetnu, the same build
  ADDRESS   RIP first, then the call trace, as printed (0x... or bare hex);
            IMAGE+OFFSET (xe+0x4f25c) is looked up in build/kmods/IMAGE.kmod

The load address is not known: it is the one for which every address of the
call trace follows a call instruction. Two addresses of the trace are enough.
"""
import bisect, re, subprocess, sys

def out(*c): return subprocess.run(c, capture_output=True, text=True, check=True).stdout
def tool(n): return out("xcrun", "-f", n).strip() if sys.platform == "darwin" else n

def symbols(path): return sorted((int(l.split()[0], 16), l.split(None, 2)[2]) for l in out(tool("llvm-nm"), "-C", "--defined-only", path).splitlines() if len(l.split(None, 2)) == 3 and l.split()[1] in "tT")

def main():
    inside = [x for x in sys.argv[2:] if "+" in x]
    for x in inside:
        image, off = x.split("+")
        syms = symbols(f"build/kmods/{image}.kmod")
        i = bisect.bisect_right([y[0] for y in syms], int(off, 16)) - 1
        print(f"  {x}  {syms[i][1]}+{int(off, 16) - syms[i][0]:#x}")
    sys.argv = [x for x in sys.argv if x not in inside]
    if inside and len(sys.argv) < 4: return
    if len(sys.argv) < 4: sys.exit(__doc__)
    a = [int(x, 16) for x in sys.argv[2:]]
    a = [x if x >> 32 else x | 0xffffffff << 32 for x in a]
    syms = symbols(sys.argv[1])
    after, call = set(), False
    p = subprocess.Popen([tool("llvm-objdump"), "-d", "--no-show-raw-insn", sys.argv[1]], stdout=subprocess.PIPE, text=True)
    for l in p.stdout:
        m = re.match(r"\s*([0-9a-f]+):\s+(\S+)", l)
        if not m: continue
        if call: after.add(int(m[1], 16))
        call = m[2].startswith("call")
    keys = [s[0] for s in syms]
    slides = set(a[1] - r for r in after if (a[1] - r) & 0xfff == 0)
    slides = [s for s in slides if all(x - s in after for x in a[1:])]
    if not slides: sys.exit("no load address fits: another build?")
    for s in slides:
        print(f"load address +{s:#x}")
        for x in a:
            i = bisect.bisect_right(keys, x - s) - 1
            print(f"  {x:#x}  {syms[i][1]}+{x - s - keys[i]:#x}")
main()
