#!/usr/bin/env python3
"""Run a driver for hardware QEMU does not have, far enough to find out
whether it falls over. The persistent memory regions of two NVMe devices of QEMU's are dressed up as
one device: its registers and its aperture are plain memory that this program
sees too and in which it plays the device, as far as drivers wait for it.

  fakepci.py ISO [--gpu 9a49] [--mem 8G] [--port 4840] [--secs 60] [--trace]

Prints what the kernel says about it. Not a test that a driver works: a test
that it does not take the system down."""
import argparse, mmap, os, struct, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__)); TOP = os.path.dirname(os.path.dirname(HERE))
ap = argparse.ArgumentParser()
ap.add_argument("iso"); ap.add_argument("--gpu", default="9a49"); ap.add_argument("--mem", default="8G"); ap.add_argument("--port", default="4840")
ap.add_argument("--secs", type=float, default=60); ap.add_argument("--cmdline", default=""); ap.add_argument("--keep", action="store_true")
a = ap.parse_args()
W = os.path.join(TOP, "build", "test", "fakepci"); os.makedirs(W, exist_ok=True)
REG, AP = os.path.join(W, "regs" + a.port), os.path.join(W, "aper" + a.port)
for f, n in ((REG, 16 << 20), (AP, 256 << 20)): open(f, "wb").truncate(0); open(f, "r+b").truncate(n)
mask = os.path.join(W, "mask" + a.port)
dev, src = "00:10.0", "00:11.0"
# (the memory is there once PMRCTL.EN is set)
lines = [f"{dev} poke e04 1", f"{src} poke e04 1",
         f"{dev} 0 {a.gpu}8086", f"{dev} 8 03000001", f"{dev} 2c 1e131043",
         f"{dev} 10 @{dev} 20", f"{dev} 14 @{dev} 24", f"{dev} 18 @{src} 20", f"{dev} 1c @{src} 24", f"{dev} 20 0", f"{dev} 24 0",
         # GGC: 8 MiB of GTT, 64 MiB stolen (BDSM: at 2 GiB - 64 MiB); no OpRegion
         f"{dev} 50 000002c1", f"{dev} 5c 7c000001", f"{dev} fc 0",
         f"{src} 0 ffffffff",
         "00:1f.0 0 a0828086"]    # the chipset next to it: Tiger Lake's
open(mask, "w").write("\n".join(lines) + "\n")
R = mmap.mmap(os.open(REG, os.O_RDWR), 16 << 20)
rd = lambda o: struct.unpack_from("<I", R, o)[0]
def wr(o, v): struct.pack_into("<I", R, o, v & 0xffffffff)
# what a Tiger Lake says about itself
wr(0x9120, 0x0)          # GEN11_EU_DISABLE .. fuses: few things off
wr(0x913c, 0x3f); wr(0x9138, 0x1); wr(0x9134, 0x0)
wr(0x9140, 0x0)
wr(0x45504, 0); wr(0x51000, 0); wr(0x51004, 0)
wr(0xd00, 0)             # RPM_CONFIG0
wr(0x1082c0, 0x7c000001); wr(0x108100, 0)
env = dict(os.environ, VM_PORT=a.port)
vm = lambda *q: subprocess.run([sys.executable, os.path.join(TOP, "tools", "vm.py"), *q], env=env, capture_output=True, text=True)
vm("stop"); time.sleep(.5)
extra = ["-object", f"memory-backend-file,id=regs,mem-path={REG},size=16M,share=on", "-object", f"memory-backend-file,id=aper,mem-path={AP},size=256M,share=on",
         "-device", "nvme,serial=a,pmrdev=regs,addr=10.0", "-device", "nvme,serial=b,pmrdev=aper,addr=11.0", "-fw_cfg", f"name=opt/freetnu.pcimask,file={mask}"]
if a.cmdline: extra += ["-fw_cfg", f"name=opt/freetnu.cmdline,string={a.cmdline}"]
r = vm("start", a.iso, "--mem", a.mem, "--cpu", "max", "--", *extra)
if r.returncode: sys.exit(r.stderr)
log = os.path.join(TOP, "build", "test", f"vm-{a.port}.log")
FW = [(0xa278, 0x0d84), (0xa188, 0x130044)] + [(0xa540 + 4 * i, 0x0d50 + 4 * i) for i in range(8)] + [(0xa560 + 4 * i, 0x0d70 + 4 * i) for i in range(4)]
IIR = [0x61818, 0x62818, 0x63818, 0x44408, 0x44418, 0x44428, 0x44438, 0x44448, 0x44468, 0x44478, 0x444f8, 0x44488]
fw = {q: 0 for q, _ in FW}
end = time.time() + a.secs
while time.time() < end:
    for o in IIR:                           # write 1 to clear: nothing is ever pending
        if rd(o): wr(o, 0)
    if rd(0x42000) != 0x0f000000: wr(0x42000, 0x0f000000)     # power gates' fuses are read
    for q, ack in FW:                       # forcewake: masked bits, acknowledged
        v = rd(q)
        if v >> 16: fw[q] = (fw[q] & ~(v >> 16)) | (v & (v >> 16)); wr(q, v & 0xffff)
        if rd(ack) != fw[q]: wr(ack, fw[q])
    for o in (0x941c,):                     # engine resets are over at once
        if rd(o): wr(o, 0)
    for b in (0x2000, 0x22000, 0x1c0000, 0x1d0000, 0x1c8000):    # RESET_CTL: ready when asked
        v = rd(b + 0xd0)
        if v >> 16: v = v & 0xffff if v >> 16 & v else 0; wr(b + 0xd0, v | 2 if v & 1 else 0)
    if rd(0x138124) >> 31: wr(0x138124, rd(0x138124) & 0x7fffff00); wr(0x138128, 0)   # pcode mailbox: done, 0
    for o in (0x45400, 0x45404, 0x45440, 0x45444, 0x45450, 0x45454):   # power wells: state follows request
        v = rd(o); n = v & 0xaaaaaaaa | (v & 0xaaaaaaaa) >> 1
        if n != v: wr(o, n)
    for o in (0x46000, 0x46070, 0x46074, 0x46080, 0x46010, 0x46014): # PLLs: locked when enabled
        v = rd(o); n = v | 1 << 30 if v >> 31 else v & ~(1 << 30)
        if n != v: wr(o, n)
    v = rd(0x45008); n = v | 1 << 30 if v >> 31 else v & ~(1 << 30)    # DBUF
    if n != v: wr(0x45008, n)
    for ch in range(9):                     # AUX: nobody answers
        o = 0x64010 + 0x100 * ch; v = rd(o)
        if v >> 31: wr(o, v & 0x7fffffff | 1 << 28)
t = open(log, "rb").read().decode("utf-8", "replace")
import re
for l in re.sub(r"\x1b\[[0-9;]*m", "", t).split("\n"):
    if re.search(r"drm|i915|gpu|kmod|panic|STOP|[Ff]ault|RIP|rip=|stack|WARN|\+0x|pci: ", l): print(l.rstrip()[:230])
print("login prompt:", "yes" if "login:" in t else "NO")
if not a.keep: vm("stop")
