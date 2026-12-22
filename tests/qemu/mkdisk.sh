#!/bin/sh
# Second disk for the tests: an ext2 image with the static test programs.
#   usage: tests/qemu/mkdisk.sh OUT.img [FILE...]     (FILEs are added at the top)
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
out="$1"; shift
d="$(mktemp -d "${TMPDIR:-/tmp}/freetnu-disk.XXXXXX")"
for c in "$here"/src/*.c; do zig cc -target x86_64-linux-musl -static -O2 "$c" -o "$d/$(basename "$c" .c)"; done
for f in "$@"; do cp "$f" "$d/"; done
mke2fs="$(command -v mke2fs || echo /opt/homebrew/opt/e2fsprogs/sbin/mke2fs)"
[ ! -e "$out" ] || rm "$out"
"$mke2fs" -q -t ext2 -d "$d" "$out" 32M
rm -r "$d"
echo "$out"
