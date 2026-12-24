#!/usr/bin/env python3
"""mkxefw.py DIR: firmware for intel-xe-test (dev-testxe.c): the headers the
xe driver checks, with nothing inside. DIR gets xe/*.bin, i915/tgl_*.bin."""
import os, struct, sys

def css(version, words=4096):
    major, minor, patch = version
    v = major << 16 | minor << 8 | patch
    key = 64 + 64 + 1
    head = struct.pack("<7I3I", 6, 32 + key, 0x10000, 0, 0x8086, 0x20261224, 32 + key + words, 64, 64, 1)
    guc = struct.pack("<6I2I11I3I", *[0] * 6, v, 1 << 16 | 20 << 8, *[0] * 11, 0, 0x10000, 0)
    return head + guc + bytes(range(256)) * (words // 64) + b"K" * (key * 4)

def cpd(entries):
    """A code partition directory: [(name, bytes)]"""
    at, table, body = 20 + 24 * len(entries), b"", b""
    for name, data in entries:
        table += struct.pack("<12sII4x", name.encode(), at + len(body), len(data))
        body += data + bytes(-len(data) % 4)
    return struct.pack("<IIBBBBII", 0x44504324, len(entries), 2, 1, 20, 0, 0x50435548, 0) + table + body

def manifest(*version):
    return struct.pack("<9I4H", 4, 32, 0x10000, 0, 0x8086, 0x20261224, 32, 0, 0, *version) + bytes(256)

def huc(): return cpd([("HUCP.man", manifest(9, 4, 13, 0)), ("huc_fw", css((9, 4, 13)))])

def gsc():
    part = cpd([("RBEP.man", manifest(104, 0, 5, 1429))])
    boot = struct.pack("<IHBBII4H", 0x55AA, 1, 2, 0, 0, 0, 0, 0, 0, 0) + struct.pack("<III", 1, 36, len(part)) + part
    boot += bytes(-len(boot) % 4096)
    head = 16 + 8 + 7 * 8
    return bytes(16) + struct.pack("<HBBI", 64, 0, 0, 0) + struct.pack("<14I", 0, 0, head, len(boot), *[0] * 10) + boot

def main():
    d = sys.argv[1]
    for sub in ("xe", "i915"): os.makedirs(os.path.join(d, sub), exist_ok=True)
    files = {"xe/lnl_gsc_1.bin": gsc(), "i915/tgl_guc_70.bin": css((70, 44, 1)), "i915/tgl_guc_70.1.1.bin": css((70, 1, 1)), "i915/tgl_huc.bin": css((7, 9, 3)), "i915/tgl_huc_7.9.3.bin": css((7, 9, 3))}
    for n in ("lnl", "bmg", "ptl"): files.update({f"xe/{n}_guc_70.bin": css((70, 49, 4)), f"xe/{n}_huc.bin": huc()})
    for n, data in files.items(): open(os.path.join(d, n), "wb").write(data)

main()
