#!/bin/sh
# Disk for tests/qemu/man.txt: a manual tree with pages as packages install
# them (tests/man), one compressed, one alias, and the expected output.
#   usage: tests/qemu/man-disk.sh OUT.img
set -eu
top="$(cd "$(dirname "$0")/../.." && pwd)"
out="$1"
d="$(mktemp -d "${TMPDIR:-/tmp}/freetnu-man.XXXXXX")"
mkdir -p "$d/man/man1" "$d/man/man8" "$d/man/man3"
cp "$top/tests/man/pkgdemo.1" "$d/man/man1/"
cp "$top/tests/man/bsddemo.8" "$d/man/man8/"
gzip -9 -c "$top/tests/man/svcdemo.8" > "$d/man/man8/svcdemo.8.gz"
printf '.so man1/pkgdemo.1\n' > "$d/man/man1/pkgalias.1"
# a subsection (name.3p in man3) and a page that exists in two sections
sed -e 's/PKGDEMO 1/PKGDEMO 3P/' -e 's/^\.TH PKGDEMO 1/.TH PKGDEMO 3p/' "$top/tests/man/pkgdemo.1" > "$d/man/man3/pkgdemo.3p"
cp "$top/tests/man/pkgdemo.1.txt" "$top/tests/man/svcdemo.8.txt" "$d/"
mke2fs="$(command -v mke2fs || echo /opt/homebrew/opt/e2fsprogs/sbin/mke2fs)"
[ ! -e "$out" ] || rm "$out"
mkdir -p "$(dirname "$out")"
"$mke2fs" -q -t ext2 -d "$d" "$out" 8M
rm -r "$d"
echo "$out"
