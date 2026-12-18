#!/bin/sh
# Assemble the FreeTNU live ISO (BIOS + UEFI hybrid, Limine).
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUILD="$ROOT/build"
LIMINE="$ROOT/third_party/limine"
ISO_ROOT="$BUILD/iso_root"
OUT="${1:-$BUILD/freetnu.iso}"

rm -rf "$ISO_ROOT"
mkdir -p "$ISO_ROOT/boot/limine" "$ISO_ROOT/EFI/BOOT"
cp "$ROOT/kernel/target/x86_64-unknown-none/release/freetnu" "$ISO_ROOT/boot/freetnu"
cp "$BUILD/initrd.tar" "$ISO_ROOT/boot/initrd.tar"
cp "$ROOT/boot/limine.conf" "$ISO_ROOT/boot/limine/limine.conf"
cp "$LIMINE/limine-bios.sys" "$LIMINE/limine-bios-cd.bin" "$LIMINE/limine-uefi-cd.bin" "$ISO_ROOT/boot/limine/"
cp "$LIMINE/BOOTX64.EFI" "$LIMINE/BOOTIA32.EFI" "$ISO_ROOT/EFI/BOOT/"

xorriso -as mkisofs -R -r -J -V FREETNU_LIVE \
    -b boot/limine/limine-bios-cd.bin -no-emul-boot -boot-load-size 4 -boot-info-table \
    -hfsplus -apm-block-size 2048 \
    --efi-boot boot/limine/limine-uefi-cd.bin -efi-boot-part --efi-boot-image \
    --protective-msdos-label "$ISO_ROOT" -o "$OUT" 2>/dev/null
"$LIMINE/limine" bios-install "$OUT" >/dev/null 2>&1
echo "ISO: $OUT ($(du -h "$OUT" | cut -f1))"
