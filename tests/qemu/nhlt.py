#!/usr/bin/env python3
"""Write the body of an ACPI table NHLT that lists MICS digital microphones,
for QEMU's -acpitable sig=NHLT,data=FILE.   usage: nhlt.py FILE [MICS]"""
import struct, sys
mics = int(sys.argv[2]) if len(sys.argv) > 2 else 2
array = {2: b"\x00\x01\x0a", 4: b"\x00\x01\x0c"}.get(mics, bytes([0, 1, 0x0F, mics]))
wave = struct.pack("<HHIIHHHHI16s", 0xFFFE, min(mics, 2), 48000, 384000, 8, 32, 22, 32, 3, bytes.fromhex("0100000000001000800000aa00389b71"))
end = struct.pack("<BBHHHIBBB", 2, 0, 0x8086, 0xAE20, 1, 1, 0, 1, 0) + struct.pack("<I", len(array)) + array + b"\x01" + wave + struct.pack("<I", 0)
open(sys.argv[1], "wb").write(b"\x01" + struct.pack("<I", len(end) + 4) + end)
