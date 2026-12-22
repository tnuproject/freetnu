#!/bin/sh
# Assemble the FreeTNU live ISO (BIOS + UEFI hybrid, Limine).
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD="$ROOT/build"
LIMINE="$ROOT/third_party/limine"
ISO_ROOT="$BUILD/iso_root"
# FreeTNU-<version>-<arch>-<edition>.iso, from the staged root's os-release
# (VERSION_ID, VARIANT_ID); build/freetnu.iso links to the last one built
osr() { sed -n "s/^$1=//p" "$BUILD/rootfs/etc/os-release" | tr -d '"'; }
VERSION="$(osr VERSION_ID)"; EDITION="$(osr VARIANT_ID)"
OUT="${1:-$BUILD/FreeTNU-${VERSION:-dev}-x86_64-${EDITION:-minimal}.iso}"

rm -rf "$ISO_ROOT"
mkdir -p "$ISO_ROOT/boot/limine" "$ISO_ROOT/EFI/BOOT"
cp "$ROOT/kernel/target/x86_64-unknown-none/release/freetnu" "$ISO_ROOT/boot/freetnu"
# large roots (the desktop edition) are gzip-compressed: the kernel unpacks
# them at boot, and the ISO stays under GitHub's 2 GiB limit for release files
if [ "$(wc -c < "$BUILD/initrd.tar")" -gt 536870912 ] || [ "${FREETNU_GZIP:-}" = 1 ]; then
    if command -v pigz >/dev/null 2>&1; then pigz -6 -n -c "$BUILD/initrd.tar"; else gzip -6 -n -c "$BUILD/initrd.tar"; fi > "$ISO_ROOT/boot/initrd.tar"
else
    cp "$BUILD/initrd.tar" "$ISO_ROOT/boot/initrd.tar"
fi
# FREETNU_CMDLINE: extra kernel options for every menu entry (test ISOs)
sed "s|^\\(    cmdline: .*\\)\$|\\1${FREETNU_CMDLINE:+ $FREETNU_CMDLINE}|" "$ROOT/boot/limine.conf" > "$ISO_ROOT/boot/limine/limine.conf"
cp "$LIMINE/limine-bios.sys" "$LIMINE/limine-bios-cd.bin" "$LIMINE/limine-uefi-cd.bin" "$ISO_ROOT/boot/limine/"
cp "$LIMINE/BOOTX64.EFI" "$LIMINE/BOOTIA32.EFI" "$ISO_ROOT/EFI/BOOT/"

xorriso -as mkisofs -R -r -J -V FREETNU_LIVE \
    -b boot/limine/limine-bios-cd.bin -no-emul-boot -boot-load-size 4 -boot-info-table \
    -hfsplus -apm-block-size 2048 \
    --efi-boot boot/limine/limine-uefi-cd.bin -efi-boot-part --efi-boot-image \
    --protective-msdos-label "$ISO_ROOT" -o "$OUT" 2>/dev/null
"$LIMINE/limine" bios-install "$OUT" >/dev/null 2>&1
[ "$OUT" = "$BUILD/freetnu.iso" ] || ln -sf "$(basename "$OUT")" "$BUILD/freetnu.iso"
echo "ISO: $OUT ($(du -h "$OUT" | cut -f1))"
