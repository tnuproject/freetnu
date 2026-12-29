#!/usr/bin/env python3
"""Write the body of an ACPI table NHLT that lists MICS digital microphones,
for QEMU's -acpitable sig=NHLT,data=FILE.   usage: nhlt.py FILE [MICS [CHANNELS...]]

With CHANNELS (2, 4) the table also says how the hardware is to be set up, as the newer
DSPs need it: for 16 kHz, and for 48 kHz with so many channels in 16, 24 and 32 bits. The
setups are not real: every word names the format it is for (devices/dev-testace.c)."""
import struct, sys
mics = int(sys.argv[2]) if len(sys.argv) > 2 else 2
wide = [int(a) for a in sys.argv[3:]]
array = {2: b"\x00\x01\x0a", 4: b"\x00\x01\x0c"}.get(mics, bytes([0, 1, 0x0F, mics]))

def form(n, rate, bits, valid, setup):
    size = n * bits // 8
    wave = struct.pack("<HHIIHHHHI16s", 0xFFFE, n, rate, rate * size, size, bits, 22, valid, 3, bytes.fromhex("0100000000001000800000aa00389b71"))
    blob = b"".join(struct.pack("<I", 0xB1000000 | n << 20 | valid << 12 | i) for i in range(200)) if setup else b""
    return wave + struct.pack("<I", len(blob)) + blob
def end(bus, forms):
    e = struct.pack("<BBHHHIBBB", 2, 0, 0x8086, 0xAE20, 1, 1, 0, 1, bus) + struct.pack("<I", len(array)) + array + bytes([len(forms)]) + b"".join(forms)
    return struct.pack("<I", len(e) + 4) + e

if wide: ends = [end(1, [form(n, 16000, 32, 32, True) for n in wide]), end(0, [form(n, 48000, b, v, True) for n in wide for b, v in ((16, 16), (32, 24), (32, 32))])]
else: ends = [end(0, [form(min(mics, 2), 48000, 32, 32, False)])]
open(sys.argv[1], "wb").write(bytes([len(ends)]) + b"".join(ends))
