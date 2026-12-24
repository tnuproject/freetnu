#!/usr/bin/env python3
"""Write the body of an SSDT with the touchpad of dev-testpad.c, for QEMU's
-acpitable sig=SSDT,rev=2,data=FILE -device testpad,addr=0x15.  usage: ssdt.py FILE [INTERRUPT]
INTERRUPT is what the table says (default 40, which QEMU does not have: the pad
is read by the clock); with -device testpad,gsi=22 and 22 here it works."""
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
def buffer(b): return b"\x11" + pkg(num(len(b)) + b)
def name(n, v): return b"\x08" + n + v
def device(n, b): return b"\x5b\x82" + pkg(n + b)
def method(n, args, b): return b"\x14" + pkg(n + bytes([args]) + b)

source = b"\\_SB.PCI0.I2C1\0"
i2c = struct.pack("<BHBBBBHBHIH", 0x8E, 15 + len(source), 1, 0, 1, 2, 0, 1, 6, 400000, 0x15) + source
irq = struct.pack("<BHBBI", 0x89, 6, 5, 1, int(sys.argv[2]) if len(sys.argv) > 2 else 0x28)
guid = bytes.fromhex("f7f6df3c67425545ad05b30a3d8938de")
# If (Arg0 == guid && Arg2 == 1) { Return (1) } Return (0), as firmware writes it
dsm = method(b"_DSM", 4, b"\xa0" + pkg(b"\x90" + b"\x93\x68" + buffer(guid) + b"\x93\x6a\x01" + b"\xa4\x01") + b"\xa4\x00")
pad = device(b"ETPD", name(b"_ADR", b"\x01") + name(b"_HID", text("ELAN1010")) + name(b"_CID", text("PNP0C50")) + name(b"_UID", b"\x01")
    + name(b"SBFB", buffer(i2c + b"\x79\0")) + name(b"SBFI", buffer(irq + b"\x79\0"))
    + method(b"_STA", 0, b"\xa4\x0a\x0f") + method(b"_CRS", 0, b"\xa4\x84" + b"SBFB" + b"SBFI" + b"\0") + dsm)
timings = lambda a, b, c: b"\x12" + pkg(b"\x03" + b"".join(b"\x0b" + struct.pack("<H", v) for v in (a, b, c)))
body = b"\x10" + pkg(b"\\\x2e_SB_PCI0" + device(b"I2C1", name(b"_ADR", num(0x00150000)) + method(b"_PS0", 0, b"")
    + name(b"SSCN", timings(0x1B0, 0x1FB, 9)) + name(b"FMCN", timings(0x64, 0xD6, 9)) + pad))
open(sys.argv[1], "wb").write(body)
