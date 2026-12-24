#!/bin/sh
# Build the kernel test programs (static, with zig) and put them in an ext2
# image for QEMU.   usage: tests/progs/build.sh [OUTDIR]   (default build/test/progs)
#   -> OUTDIR/bin/*, OUTDIR/progs.img (attach it as an IDE disk, mount in the guest)
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:-$here/../../build/test/progs}"
mke2fs="$(command -v mke2fs || echo /opt/homebrew/opt/e2fsprogs/sbin/mke2fs)"
mkdir -p "$out/bin"
cflags="-static -O2 -fno-stack-protector -fno-sanitize=all -Wall"
# 32-bit code and descriptor bases need addresses below 4 GiB
zig cc -target x86_64-linux-musl $cflags -fno-pie -no-pie -mno-red-zone "$here/segstress.c" -o "$out/bin/segstress"
zig cc -target x86-linux-musl $cflags "$here/seg32.c" -o "$out/bin/seg32"
zig cc -target x86_64-linux-musl $cflags "$here/basics.c" -o "$out/bin/basics64"
zig cc -target x86-linux-musl $cflags "$here/basics.c" -o "$out/bin/basics32"
zig cc -target x86_64-linux-musl $cflags "$here/ns_escape.c" -o "$out/bin/ns_escape"
zig cc -target x86_64-linux-musl $cflags "$here/runas.c" -o "$out/bin/runas"
zig cc -target x86_64-linux-musl $cflags "$here/stacklayout.c" -o "$out/bin/stacklayout64"
zig cc -target x86-linux-musl $cflags "$here/stacklayout.c" -o "$out/bin/stacklayout32"
zig cc -target x86_64-linux-musl $cflags "$here/epoll.c" -o "$out/bin/epoll"
zig cc -target x86_64-linux-musl $cflags "$here/regress.c" -o "$out/bin/regress64"
zig cc -target x86-linux-musl $cflags "$here/regress.c" -o "$out/bin/regress32"
zig cc -target x86_64-linux-musl $cflags -pthread "$here/posix.c" -o "$out/bin/posix64"
zig cc -target x86-linux-musl $cflags -pthread "$here/posix.c" -o "$out/bin/posix32"
zig cc -target x86_64-linux-musl $cflags "$here/devmap.c" -o "$out/bin/devmap"
zig cc -target x86_64-linux-musl $cflags "$here/fwload.c" -o "$out/bin/fwload"
zig cc -target x86_64-linux-musl $cflags "$here/xetest.c" -o "$out/bin/xetest"
zig cc -target x86_64-linux-musl $cflags "$here/nouveautest.c" -o "$out/bin/nouveautest"
zig cc -target x86_64-linux-musl $cflags "$here/uevent.c" -o "$out/bin/uevent"
zig cc -target x86_64-linux-musl $cflags "$here/cgroup.c" -o "$out/bin/cgroup"
zig cc -target x86_64-linux-musl $cflags "$here/kmodns.c" -o "$out/bin/kmodns"
zig cc -target x86_64-linux-musl $cflags "$here/ksleep.c" -o "$out/bin/ksleep"
zig cc -target x86_64-linux-musl $cflags "$here/steamreg.c" -o "$out/bin/steamreg64"
zig cc -target x86_64-linux-musl $cflags "$here/camera.c" -o "$out/bin/camera"
zig cc -target x86_64-linux-musl $cflags "$here/mic.c" -lm -o "$out/bin/mic"
zig cc -target x86-linux-musl $cflags "$here/steamreg.c" -o "$out/bin/steamreg32"
zig cc -target x86_64-linux-musl $cflags "$here/random.c" -o "$out/bin/random"
zig cc -target x86_64-linux-musl $cflags -pthread "$here/futex.c" -o "$out/bin/futex"
zig cc -target x86_64-linux-musl $cflags -pthread "$here/exitrace.c" -o "$out/bin/exitrace"
zig cc -target x86_64-linux-musl $cflags "$here/clonefs.c" -o "$out/bin/clonefs"
zig cc -target x86_64-linux-musl $cflags "$here/x87cross.c" -o "$out/bin/x87cross"
zig cc -target x86_64-linux-musl $cflags "$here/mapshared.c" -o "$out/bin/mapshared"
zig cc -target x86_64-linux-musl $cflags "$here/eatmem.c" -o "$out/bin/eatmem"
# driver images for tests/qemu/kmod.txt, linked for the kernel built last
sh "$here/../kmod/build.sh" "$out" > /dev/null
rm -f "$out/progs.img"
"$mke2fs" -q -t ext2 -d "$out/bin" "$out/progs.img" 64M
echo "$out/progs.img"
