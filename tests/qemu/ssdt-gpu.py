#!/usr/bin/env python3
"""Write the body of an SSDT that gives the port of the simulated GPU
(devices/dev-testgpu.c) what an Optimus laptop has: a power resource for the
port and the GPU (_PR0, _PR3), and the GPU's _DSM and _ROM. For QEMU's
-acpitable sig=SSDT,rev=2,data=FILE with the port at device 6, function 0.
usage: ssdt-gpu.py FILE"""
import importlib.util, os, sys
sys.argv, args = [sys.argv[0], os.devnull], sys.argv[1:]
spec = importlib.util.spec_from_file_location("laptop", os.path.join(os.path.dirname(os.path.abspath(__file__)), "ssdt-laptop.py"))
a = importlib.util.module_from_spec(spec); spec.loader.exec_module(a)
pkg, num, name, device, method, package, ret, store, text = a.pkg, a.num, a.name, a.device, a.method, a.package, a.ret, a.store, a.text
def scope(n, b): return b"\x10" + pkg(n + b)
def power(n, b): return b"\x5b\x84" + pkg(n + b"\x00" + b"\x00\x00" + b)
def sleep(ms): return b"\x5b\x22" + num(ms)
def buffer(b): return b"\x11" + pkg(num(len(b)) + b)
sw = b"\x5b\x80" + b"GSWP" + b"\x01" + b"\x0b\xe0\x05" + b"\x0a\x04" + b"\x5b\x81" + pkg(b"GSWP" + b"\x03" + a.field(b"GSWT"))
res = power(b"PG00", method(b"_STA", 0, ret(b"GSWT")) + method(b"_ON_", 0, store(num(1), b"GSWT") + sleep(20)) + method(b"_OFF", 0, store(num(0), b"GSWT")))
dsm = method(b"_DSM", 4, ret(buffer(bytes([0x0B, 0, 0, 0]))))
rom = method(b"_ROM", 2, ret(buffer(b"\x55\xaa" + bytes(4094))))
lists = name(b"_PR0", package(b"PG00")) + name(b"_PR3", package(b"PG00"))
gpu = device(b"PEGP", name(b"_ADR", num(0)) + dsm + rom + method(b"_PS0", 0, b"") + method(b"_PS3", 0, b""))
port = device(b"PEG1", name(b"_ADR", num(0x60000)) + sw + res + lists + gpu)
open(args[0], "wb").write(scope(b"\\\x2e_SB_PCI0", port))
