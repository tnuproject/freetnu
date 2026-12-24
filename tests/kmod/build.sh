#!/bin/sh
# Driver images for the loader's test, linked for the kernel that was built
# last, and the rest of the test programs.
#   usage: tests/kmod/build.sh [OUTDIR]     (default build/test/progs; run before tests/progs/build.sh makes the disk)
#   -> OUTDIR/bin/kmod/*.kmod
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
top="$here/../.."
out="${1:-$top/build/test/progs}/bin/kmod"
kernel="$top/kernel/target/x86_64-unknown-none/release/freetnu"
mk="python3 $top/tools/mkkmod.py --kernel $kernel"
mkdir -p "$out"
$mk -o "$out/hello.kmod" "$here/hello.c"
$mk -o "$out/dep.kmod" --needs "$out/hello.kmod" "$here/dep.c"
$mk --missing-ok -o "$out/unresolved.kmod" "$here/unresolved.c"
$mk -o "$out/failing.kmod" "$here/failing.c"
# the same image as hello, made for another kernel
python3 "$top/tools/mkkmod.py" --id 00112233445566778899aabbccddeeff00112233 -o "$out/otherkernel.kmod" "$here/hello.c"
# and hello with its data segment marked executable too: no linker makes
# this, an attacker's file could say it
python3 - "$out/hello.kmod" "$out/wx.kmod" <<'PY'
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read())
phoff, = struct.unpack_from("<Q", b, 32)
phnum, = struct.unpack_from("<H", b, 56)
for i in range(phnum):
    typ, flags = struct.unpack_from("<II", b, phoff + i * 56)
    if typ == 1 and flags & 2: struct.pack_into("<I", b, phoff + i * 56 + 4, flags | 1)
open(sys.argv[2], "wb").write(b)
PY
ls -l "$out"
