#!/usr/bin/env python3
"""Where the kernel spends its time in a guest started by tools/vm.py: samples
of the call stack of the CPUs in the kernel that do not wait for its lock.
  vmprof.py [PORT] [SAMPLES] [KERNEL]"""
import bisect, collections, os, re, socket, subprocess, sys, time
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
port = int(sys.argv[1]) if len(sys.argv) > 1 else 4660
count = int(sys.argv[2]) if len(sys.argv) > 2 else 60
K = sys.argv[3] if len(sys.argv) > 3 else ROOT + "/kernel/target/x86_64-unknown-none/release/freetnu"
od = subprocess.check_output(["xcrun", "-f", "llvm-objdump"], text=True).strip()
syms = []
for l in subprocess.check_output([od, "-t", "--demangle", K], text=True).splitlines():
    m = re.match(r"([0-9a-f]{16}).*\.text\s+([0-9a-f]+)\s+(?:\.hidden )?(.+)", l)
    if m: syms.append((int(m[1], 16), int(m[2], 16), re.sub(r"freetnu\[[0-9a-f]+\]::|<|>", "", m[3])))
syms.sort(); addrs = [s[0] for s in syms]
def name(x):
    i = bisect.bisect_right(addrs, x) - 1
    return syms[i][2] if i >= 0 and x < syms[i][0] + max(syms[i][1], 1) else None
s = socket.create_connection(("127.0.0.1", port + 1)); s.settimeout(5)
def mon(c):
    s.sendall(c.encode() + b"\n"); b = b""
    while not b.rstrip().endswith(b"(qemu)") or b.count(b"(qemu)") < 1: b += s.recv(65536)
    return b.decode("latin1")
time.sleep(.3); s.recv(65536)
# the slide: the IDT handler table is not known, take it from the page of a `pause`
idle = lambda n: n and ("bkl_enter" in n or "bkl_wait" in n or "smp::lock" in n)
slide = None
top, stacks, waiting, n = collections.Counter(), collections.Counter(), 0, 0
dis = [int(m[1], 16) for m in re.finditer(r"^\s*([0-9a-f]+):\s+pause", subprocess.check_output([od, "-d", "--no-show-raw-insn", K], text=True), re.M)]
spin = [p for p in dis if idle(name(p))]
for _ in range(count):
    regs = mon("info registers -a")
    for i, c in enumerate(re.split(r"CPU#\d+", regs)[1:]):
        if "CPL=0" not in c or "HLT=1" in c: continue
        rip = int(re.search(r"RIP=([0-9a-f]+)", c)[1], 16); rsp = int(re.search(r"RSP=([0-9a-f]+)", c)[1], 16)
        if slide is None:
            for p in spin:
                for d in (0, 2):
                    if (rip - p - d) % 4096 == 0: slide = rip - p - d
            if slide is None: continue
        f = name(rip - slide)
        if idle(f): waiting += 1; continue
        n += 1
        mon(f"cpu {i}")
        words = [int(w, 16) for w in re.findall(r"0x([0-9a-f]{16})", re.sub(r"^[0-9a-f]+:", "", mon(f"x/160gx {rsp:#x}"), flags=re.M))]
        chain = [f] + [x for x in (name(w - slide) for w in words) if x]
        out = []
        for x in chain:
            if not out or out[-1] != x: out.append(x)
        for x in set(out): top[x] += 1
        stacks[" < ".join(out[:7])] += 1
print(f"{n} samples in the kernel, {waiting} waiting for the lock")
for k, v in top.most_common(22): print(f"{v:5} {k[:120]}")
print("--")
for k, v in stacks.most_common(8): print(f"{v:5} {k[:420]}")
