#!/bin/sh
# Assemble the FreeTNU live ISO (BIOS + UEFI hybrid, Limine).
# FREETNU_ARCH=aarch64: the one for 64-bit ARM (UEFI)
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD="$ROOT/build"
# (the one for UEFI and for the ISO, see the Makefile)
LIMINE="$ROOT/third_party/limine/new"
ISO_ROOT="$BUILD/iso_root"
ARCH="${FREETNU_ARCH:-x86_64}"
case "$ARCH" in
    x86_64) S=""; KERNEL="$ROOT/kernel/target/x86_64-unknown-none/release/freetnu" ;;
    # (from its version 12 on Limine takes no kernel for ARM that speaks revision 3 of its protocol, as ours does)
    aarch64) S="-aarch64"; LIMINE="$ROOT/third_party/limine"; KERNEL="$ROOT/kernel/target/aarch64-unknown-none-softfloat/release/freetnu" ;;
    *) echo "mkiso: FREETNU_ARCH=$ARCH?"; exit 1 ;;
esac
INITRD="$BUILD/initrd$S.tar"
# FreeTNU-<version>-<arch>-<edition>.iso, from the staged root's os-release
# (VERSION_ID, VARIANT_ID); build/freetnu.iso links to the last one built
osr() { sed -n "s/^$1=//p" "$BUILD/rootfs$S/etc/os-release" | tr -d '"'; }
VERSION="$(osr VERSION_ID)"; EDITION="$(osr VARIANT_ID)"
OUT="${1:-$BUILD/FreeTNU-${VERSION:-dev}-$ARCH-${EDITION:-minimal}.iso}"

rm -rf "$ISO_ROOT"
mkdir -p "$ISO_ROOT/boot/limine" "$ISO_ROOT/EFI/BOOT"
cp "$KERNEL" "$ISO_ROOT/boot/freetnu"
# large roots (all but the smallest) are gzip-compressed: the kernel unpacks
# them at boot, and the ISO stays under GitHub's 2 GiB limit for release files
if [ "$(wc -c < "$INITRD")" -gt 268435456 ] || [ "${FREETNU_GZIP:-}" = 1 ]; then
    python3 "$ROOT/tools/pgzip.py" "$INITRD" "$ISO_ROOT/boot/initrd.tar"
else
    cp "$INITRD" "$ISO_ROOT/boot/initrd.tar"
fi
# FREETNU_CMDLINE: extra kernel options for every menu entry (test ISOs)
sed "s|^\\(    cmdline: .*\\)\$|\\1${FREETNU_CMDLINE:+ $FREETNU_CMDLINE}|" "$ROOT/boot/limine.conf" > "$ISO_ROOT/boot/limine/limine.conf"
cp "$LIMINE/limine-uefi-cd.bin" "$ISO_ROOT/boot/limine/"

if [ "$ARCH" = x86_64 ]; then
    cp "$LIMINE/limine-bios.sys" "$LIMINE/limine-bios-cd.bin" "$ISO_ROOT/boot/limine/"
    cp "$LIMINE/BOOTX64.EFI" "$LIMINE/BOOTIA32.EFI" "$ISO_ROOT/EFI/BOOT/"
    xorriso -as mkisofs -R -r -J -V FREETNU_LIVE \
        -b boot/limine/limine-bios-cd.bin -no-emul-boot -boot-load-size 4 -boot-info-table \
        -hfsplus -apm-block-size 2048 \
        --efi-boot boot/limine/limine-uefi-cd.bin -efi-boot-part --efi-boot-image \
        --protective-msdos-label "$ISO_ROOT" -o "$OUT" 2>/dev/null
    "$LIMINE/limine" bios-install "$OUT" >/dev/null 2>&1
else
    # what is only for PCs has no line in the menu
    python3 - "$ISO_ROOT/boot/limine/limine.conf" <<'P'
import re, sys
t = open(sys.argv[1]).read()
head, *entries = re.split(r"(?m)^(?=/)", t)
open(sys.argv[1], "w").write(head + "".join(e for e in entries if not re.search(r"iwx=off|safe mode", e)))
P
    cp "$LIMINE/BOOTAA64.EFI" "$ISO_ROOT/EFI/BOOT/"
    xorriso -as mkisofs -R -r -J -V FREETNU_LIVE \
        --efi-boot boot/limine/limine-uefi-cd.bin -efi-boot-part --efi-boot-image \
        --protective-msdos-label "$ISO_ROOT" -o "$OUT" 2>/dev/null
    echo "ISO: $OUT ($(du -h "$OUT" | cut -f1))"
    exit
fi
[ "$OUT" = "$BUILD/freetnu.iso" ] || ln -sf "$(basename "$OUT")" "$BUILD/freetnu.iso"
echo "ISO: $OUT ($(du -h "$OUT" | cut -f1))"
