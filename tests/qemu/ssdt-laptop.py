#!/usr/bin/env python3
"""Write the body of an SSDT that makes the virtual machine a laptop: battery,
mains, lid and the WMI switches of an ASUS (charge limit, power profile,
keyboard light), over the ports of devices/dev-testlaptop.c. For QEMU's
-acpitable sig=SSDT,rev=2,data=FILE -device testlaptop,id=lap.
usage: ssdt-laptop.py FILE"""
import struct, sys

def pkg(b):
    n = len(b) + 1
    if n < 64: return bytes([n]) + b
    n = len(b) + 2
    if n < 4096: return bytes([0x40 | n & 15, n >> 4]) + b
    n = len(b) + 3
    return bytes([0x80 | n & 15, n >> 4 & 255, n >> 12]) + b
def num(v): return b"\x0c" + struct.pack("<I", v)
def text(s): return b"\x0d" + s.encode() + b"\0"
def name(n, v): return b"\x08" + n + v
def device(n, b): return b"\x5b\x82" + pkg(n + b)
def method(n, args, b): return b"\x14" + pkg(n + bytes([args]) + b)
def package(*v): return b"\x12" + pkg(bytes([len(v)]) + b"".join(v))
def ret(v): return b"\xa4" + v
def when(a, b, then): return b"\xa0" + pkg(b"\x93" + a + b + then)      # If (a == b) { then }
def store(a, b): return b"\x70" + a + b
def index(p, i): return b"\x88" + p + num(i) + b"\0"
def both(a, b): return b"\x7b" + a + b + b"\0"
def either(a, b): return b"\x7d" + a + b + b"\0"
def eisa(s):
    v = [ord(c) - 0x40 for c in s[:3]]
    w = v[0] << 26 | v[1] << 21 | v[2] << 16 | int(s[3:], 16)
    return b"\x0c" + struct.pack(">I", w)
ARG = [bytes([0x68 + i]) for i in range(7)]

def field(n):       # a 32-bit unit of a field: its name, its size in bits as a package length
    return n + bytes([0x40 | 32 & 15, 32 >> 4])
regs = [b"XSTA", b"XRAT", b"XCHG", b"XVOL", b"XMNS", b"XLIM", b"XPRO", b"XLGT"]
ports = b"\x5b\x80" + b"XPRT" + b"\x01" + b"\x0b\xc0\x05" + b"\x0a\x20" + b"\x5b\x81" + pkg(b"XPRT" + b"\x03" + b"".join(map(field, regs)))

FULL = 50000
battery = device(b"BAT0", name(b"_HID", eisa("PNP0C0A")) + name(b"_UID", b"\0") + method(b"_STA", 0, ret(num(0x1F)))
    + name(b"XBIF", package(num(0), num(63000), num(FULL), num(1), num(11550), num(5000), num(2500), num(1), num(1), text("ASUS Battery"), text("0042"), text("LION"), text("ASUSTeK")))
    + method(b"_BIF", 0, ret(b"XBIF"))
    + name(b"XBST", package(num(0), num(0), num(0), num(0)))
    + method(b"_BST", 0, b"".join(store(r, index(b"XBST", i)) for i, r in enumerate(regs[:4])) + ret(b"XBST")))
mains = device(b"AC0_", name(b"_HID", text("ACPI0003")) + method(b"_PSR", 0, ret(b"XMNS")) + method(b"_STA", 0, ret(num(15))))
lid = device(b"LID_", name(b"_HID", eisa("PNP0C0D")) + method(b"_LID", 0, when(both(b"XLGT", num(0x100)), num(0x100), ret(num(1))) + ret(num(0))))
HERE = num(0x10000)
wmi = device(b"ATKD", name(b"_HID", eisa("PNP0C14")) + name(b"_UID", text("ATK")) + method(b"WMNB", 3,
    b"\x8a" + ARG[2] + num(0) + b"IIA0" + b"\x8a" + ARG[2] + num(4) + b"IIA1"
    + when(ARG[1], num(0x53545344),
        when(b"IIA0", num(0x00120057), ret(HERE)) + when(b"IIA0", num(0x00120075), ret(either(HERE, b"XPRO")))
        + when(b"IIA0", num(0x00050021), ret(either(HERE, both(b"XLGT", num(0xFF))))) + ret(num(0xFFFFFFFE)))
    + when(ARG[1], num(0x53564544),
        when(b"IIA0", num(0x00120057), store(b"IIA1", b"XLIM") + ret(num(1))) + when(b"IIA0", num(0x00120075), store(b"IIA1", b"XPRO") + ret(num(1)))
        + when(b"IIA0", num(0x00050021), store(either(both(b"XLGT", num(0x100)), both(b"IIA1", num(0x7F))), b"XLGT") + ret(num(1))) + ret(num(0)))
    + ret(num(0))))
open(sys.argv[1], "wb").write(b"\x10" + pkg(b"\\_SB_" + ports + battery + mains + lid + wmi))
