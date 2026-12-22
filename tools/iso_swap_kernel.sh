#!/bin/sh
# Put another kernel in an existing live ISO (to try a kernel without
# rebuilding the root).   usage: tools/iso_swap_kernel.sh IN.iso KERNEL OUT.iso
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
[ $# = 3 ] || { sed -n 2,3p "$0"; exit 1; }
xorriso -indev "$1" -outdev "$3" -boot_image any replay -map "$2" /boot/freetnu -commit 2>/dev/null
"$ROOT/third_party/limine/limine" bios-install "$3" >/dev/null 2>&1
echo "$3"
