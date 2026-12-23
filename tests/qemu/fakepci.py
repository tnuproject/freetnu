#!/usr/bin/env python3
"""Run a driver for hardware QEMU does not have, far enough to find out
whether it falls over. The persistent memory regions of two NVMe devices of QEMU's are dressed up as
one device: its registers and its aperture are plain memory that this program
sees too and in which it plays the device, as far as drivers wait for it.

  fakepci.py ISO [--gpu 9a49 | --id 8086:a0f0 --class 028000] [--mem 8G] [--port 4840] [--secs 60] [--trace]

Prints what the kernel says about it. Not a test that a driver works: a test
that it does not take the system down."""
import argparse, mmap, os, struct, subprocess, sys, time
HERE = os.path.dirname(os.path.abspath(__file__)); TOP = os.path.dirname(os.path.dirname(HERE))
ap = argparse.ArgumentParser()
ap.add_argument("iso"); ap.add_argument("--id"); ap.add_argument("--class", dest="cls", default="028000"); ap.add_argument("--uefi", action="store_true"); ap.add_argument("--gpu", default="9a49"); ap.add_argument("--mem", default="8G"); ap.add_argument("--port", default="4840")
ap.add_argument("--secs", type=float, default=60); ap.add_argument("--cmdline", default=""); ap.add_argument("--keep", action="store_true")
a = ap.parse_args()
W = os.path.join(TOP, "build", "test", "fakepci"); os.makedirs(W, exist_ok=True)
REG, AP = os.path.join(W, "regs" + a.port), os.path.join(W, "aper" + a.port)
for f, n in ((REG, 16 << 20), (AP, 256 << 20)): open(f, "wb").truncate(0); open(f, "r+b").truncate(n)
mask = os.path.join(W, "mask" + a.port)
dev, src = "00:10.0", "00:11.0"
ven, prod = a.id.split(":") if a.id else ("8086", a.gpu)
# (the memory is there once PMRCTL.EN is set)
lines = [f"{dev} poke e04 1", f"{src} poke e04 1",
         f"{dev} 0 {prod}{ven}", f"{dev} 8 {a.cls if a.id else '030000'}01", f"{dev} 2c 1e131043",
         f"{dev} 10 @{dev} 20", f"{dev} 14 @{dev} 24", f"{dev} 18 @{src} 20", f"{dev} 1c @{src} 24", f"{dev} 20 0", f"{dev} 24 0",
         # GGC: 8 MiB of GTT, 64 MiB stolen (BDSM: at 2 GiB - 64 MiB); no OpRegion
         f"{dev} 50 000002c1", f"{dev} 5c 7c000001", f"{dev} fc @{dev} 20 600000",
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
if ven == "10de":        # GA107 (RTX 3050 of a laptop): PMC_BOOT_0, BOOT_1, BOOT_42; its power gates are open
    for o, v in ((0x0, 0xb77000a1), (0x4, 0), (0xa00, 0x177a1000), (0x88000, int(prod + ven, 16)), (0x118128, 0xff), (0x118234, 0x3ff)): wr(o, v)
def edid():
    dtd = struct.pack("<H", 14850) + bytes([0x80, 0x18, 0x71, 0x38, 0x2d, 0x40, 0x30, 0x20, 0x35, 0, 0x58, 0xc2, 0x10, 0, 0, 0x1a])   # 1920x1080 at 60
    b = bytes([0, 255, 255, 255, 255, 255, 255, 0, 0x09, 0xe5, 1, 0, 0, 0, 0, 0, 1, 31, 1, 4, 0xa5, 34, 19, 120, 2]) + bytes([0xee, 0x95, 0xa3, 0x54, 0x4c, 0x99, 0x26, 0x0f, 0x50, 0x54, 0, 0, 0]) + b"\1" * 16 + dtd
    b += b"".join(b"\0\0\0" + bytes([t]) + b"\0" + (x + b"\n").ljust(13) for t, x in ((0xfe, b"FAKE PANEL"), (0xfe, b"NV156FHM"), (0x10, b"")))
    b = b.ljust(127, b"\0")[:127]
    return b + bytes([-sum(b) & 255])
EDID = edid()
def opregion():
    """The machine's video tables: one internal panel (eDP) on port A."""
    child = struct.pack("<HH10sHBBBBHB", 0x8, 0x78c6, bytes(10), 0, 10, 0, 0, 0, 0, 0) + bytes([0, 0, 0x40]) + bytes(13)
    block = lambda i, d: bytes([i]) + struct.pack("<H", len(d)) + d
    bdb = block(1, bytes([0, 0, 0, 0, 0x04, 0, 0])) + block(2, bytes([2, 1, 8, 0, len(child)]) + child) + block(40, bytes(33)) + block(12, bytes(23))
    bdb = b"BIOS_DATA_BLOCK " + struct.pack("<HHH", 237, 22, 22 + len(bdb)) + bdb
    vbt = b"$VBT TIGERLAKE".ljust(20) + struct.pack("<HHHBBI", 100, 48, 48 + len(bdb), 0, 0, 48) + bytes(16) + bdb
    return (b"IntelGraphicsMem" + struct.pack("<I", 8) + bytes([0, 0, 0, 2]) + bytes(64) + struct.pack("<II", 0x1d, 0)).ljust(0x400, b"\0") + vbt
o = opregion(); R[0x600000:0x600000 + len(o)] = o
DPCD = bytearray(0x3000)
DPCD[0:16] = bytes([0x14, 0x14, 0xc4, 0x81, 1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0]); DPCD[0x202:0x206] = bytes([0x77, 0x77, 0x81, 0]); DPCD[0x600] = 1; DPCD[0x700:0x703] = bytes([4, 0x1b, 6])
i2c = 0
def aux(o):
    """One transfer on the panel's AUX channel: DPCD or, through it, EDID."""
    global i2c
    c = rd(o); n = c >> 20 & 31
    m = b"".join(struct.pack(">I", rd(o + 4 + 4 * i)) for i in range(5))[:n]
    cmd, adr, sz = m[0] >> 4, (m[0] & 15) << 16 | m[1] << 8 | m[2], (m[3] + 1 if n > 3 else 0)
    if cmd & 8:
        if cmd & 1: r = bytes([0]) + bytes(DPCD[adr:adr + sz]).ljust(sz, b"\0")
        else:
            if adr + sz <= len(DPCD): DPCD[adr:adr + sz] = m[4:4 + sz]
            r = b"\0"
    elif adr != 0x50: r = b"\x40"                          # I2C: nobody there
    elif cmd & 1: r = b"\0" + bytes(EDID[(i2c + k) & 127] for k in range(sz)); i2c += sz
    else: i2c = m[4] if sz else i2c; r = b"\0"
    r20 = r.ljust(20, b"\0")
    for i in range(5): wr(o + 4 + 4 * i, struct.unpack_from(">I", r20, 4 * i)[0])
    wr(o, c & ~(0x81f00000 | 1 << 28 | 1 << 25) | 1 << 30 | len(r) << 20)
env = dict(os.environ, VM_PORT=a.port)
vm = lambda *q: subprocess.run([sys.executable, os.path.join(TOP, "tools", "vm.py"), *q], env=env, capture_output=True, text=True)
vm("stop"); time.sleep(.5)
extra = ["-object", f"memory-backend-file,id=regs,mem-path={REG},size=16M,share=on", "-object", f"memory-backend-file,id=aper,mem-path={AP},size=256M,share=on",
         "-device", "nvme,serial=a,pmrdev=regs,addr=10.0", "-device", "nvme,serial=b,pmrdev=aper,addr=11.0", "-fw_cfg", f"name=opt/freetnu.pcimask,file={mask}"]
if a.cmdline: extra += ["-fw_cfg", f"name=opt/freetnu.cmdline,string={a.cmdline}"]
r = vm("start", a.iso, *(["--uefi"] if a.uefi else []), "--mem", a.mem, "--cpu", "max", "--", *extra)
if r.returncode: sys.exit(r.stderr)
log = os.path.join(TOP, "build", "test", f"vm-{a.port}.log")
FW = [(0xa278, 0x0d84), (0xa188, 0x130044)] + [(0xa540 + 4 * i, 0x0d50 + 4 * i) for i in range(8)] + [(0xa560 + 4 * i, 0x0d70 + 4 * i) for i in range(4)]
IIR = [0x61818, 0x62818, 0x63818, 0x44408, 0x44418, 0x44428, 0x44438, 0x44448, 0x44468, 0x44478, 0x444f8, 0x44488, 0x60818, 0xc4008]
fw = {q: 0 for q, _ in FW}
end = time.time() + a.secs
while time.time() < end:
    if ven == "10de":                       # its clock runs
        t = time.time_ns(); wr(0x9400, t & 0xffffffe0); wr(0x9410, t >> 32); time.sleep(.001); continue
    if a.id:                                # Intel Wi-Fi: the clock runs when asked, the card is ours
        for o, b, r in ((0x24, 4, 1), (0x24, 8, 1), (0x0, 1 << 22, 1 << 22), (0x0, 1 << 27, 1 << 25), (0x20, 1 << 9, 1 << 8)):
            v = rd(o)
            if v & b and not v & r: wr(o, v | r)
        time.sleep(.0005); continue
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
    if rd(0x64010) >> 31: aux(0x64010)
    for ch in range(1, 9):                  # the other AUX channels: nobody answers
        o = 0x64010 + 0x100 * ch; v = rd(o)
        if v >> 31: wr(o, v & ~(1 << 31 | 1 << 25 | 1 << 30) | 1 << 28)
    v = 0xc0000008 if rd(0xc7204) & 1 else 0    # panel power
    if rd(0xc7200) != v: wr(0xc7200, v)
    for o in (0x64000, 0x64100, 0x64200):   # port buffers: idle unless on
        v = rd(o); n = v & ~0x80 if v >> 31 else v | 0x80
        if n != v: wr(o, n)
    for o in (0x70008, 0x71008, 0x72008, 0x7f008):   # pipes run when enabled
        v = rd(o); n = v | 1 << 30 if v >> 31 else v & ~(1 << 30)
        if n != v: wr(o, n)
    for o in (0x46010, 0x46014, 0x46018):   # PLL power
        v = rd(o); n = v | 1 << 26 if v >> 27 & 1 else v & ~(1 << 26)
        if n != v: wr(o, n)
    wr(0x60544, 0x02000000)                 # link: idle pattern sent
    now = time.time(); wr(0x70040, int(now * 60)); wr(0x70000, int(now * 60 % 1 * 1125)); wr(0x44070, int(now * 1e6))
t = open(log, "rb").read().decode("utf-8", "replace")
import re
for l in re.sub(r"\x1b\[[0-9;]*m", "", t).split("\n"):
    if re.search(r"nvidia|NVRM|drm|i915|gpu|kmod|panic|STOP|[Ff]ault|RIP|rip=|stack|WARN|\+0x|pci: ", l): print(l.rstrip()[:230])
print("login prompt:", "yes" if "login:" in t else "NO")
if not a.keep: vm("stop")
