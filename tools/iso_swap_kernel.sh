#!/bin/sh
# Put another kernel in an existing live ISO (to try a kernel without
# rebuilding the root; BIOS boot only).   usage: tools/iso_swap_kernel.sh IN.iso KERNEL OUT.iso
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
[ $# = 3 ] || { sed -n 2,3p "$0"; exit 1; }
[ "$1" != "$3" ] || { echo "IN and OUT are the same file"; exit 1; }
rm -f "$3" # xorriso refuses to write over another image
xorriso -indev "$1" -outdev "$3" -boot_image any replay -map "$2" /boot/freetnu -commit >"$3.log" 2>&1 || true # warnings about the boot records also exit non-zero
grep -q "completed successfully" "$3.log" || { cat "$3.log"; exit 1; }
rm -f "$3.log"
"$ROOT/third_party/limine/limine" bios-install "$3" >/dev/null 2>&1
echo "$3"
