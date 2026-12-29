# FreeTNU build system
QEMU      ?= qemu-system-x86_64
QEMU_MEM  ?= 1G
OVMF      ?= $(firstword $(wildcard /opt/homebrew/share/qemu/edk2-x86_64-code.fd /usr/share/qemu/edk2-x86_64-code.fd /usr/share/OVMF/OVMF_CODE.fd))
# editions: minimal (default), server, kde-desktop (or desktop) -> build/FreeTNU-<ver>-x86_64-<edition>.iso
# (build/freetnu.iso links to the last one built)
EDITION   ?= minimal
ISO       := build/freetnu.iso
# pinned: installed systems keep this limine-bios.sys, and OTA updates must match it
LIMINE_TAG := v9.6.7-binary
# for UEFI, and on the ISO: it finds its drive on more computers (Fast Boot, drives that take no large
# reads, Ventoy without UEFI). An installed system that starts by UEFI needs nothing of the other.
# On ARM the other one stays: the new one asks for revision 6 of its protocol there.
LIMINE_NEW := v12.12.0
# Built from its source with boot/limine.patch: a line that fills while the files are read, and larger
# reads from a CD or DVD. (Needs clang, lld, llvm, nasm and mtools.)
LIMINE_SUM := 5c33bcdccdf7bba02cd0be2d9621bb7db09187a0d9ed988d3babed6715ccb49d
KERNEL    := kernel/target/x86_64-unknown-none/release/freetnu
QEMU_ARGS := -M q35 -m $(QEMU_MEM) -cdrom $(ISO) -serial stdio -no-reboot \
             -device qemu-xhci -device usb-kbd

.PHONY: all kernel kmods userland rootfs iso iso-server iso-desktop iso-arm isos release universe run run-uefi run-headless clean limine check-man

all: iso

third_party/limine/limine:
	git clone https://github.com/limine-bootloader/limine --branch=$(LIMINE_TAG) --depth=1 third_party/limine
	$(MAKE) -C third_party/limine

third_party/limine/new/limine: third_party/limine/limine boot/limine.patch
	rm -rf third_party/limine/src && mkdir -p third_party/limine/src third_party/limine/new
	curl -fsSL --retry 5 -o third_party/limine/src.tar.xz https://github.com/limine-bootloader/limine/releases/download/$(LIMINE_NEW)/limine-$(LIMINE_NEW:v%=%).tar.xz
	python3 -c 'import hashlib,sys; sys.exit(hashlib.sha256(open("third_party/limine/src.tar.xz","rb").read()).hexdigest() != "$(LIMINE_SUM)")'
	tar xf third_party/limine/src.tar.xz -C third_party/limine/src --strip-components=1
	patch -d third_party/limine/src -p1 < boot/limine.patch
	cd third_party/limine/src && ./configure --enable-bios --enable-bios-cd --enable-uefi-x86-64 --enable-uefi-ia32 --enable-uefi-cd \
		TOOLCHAIN_FOR_TARGET=llvm- CC_FOR_TARGET=clang LD_FOR_TARGET=ld.lld >/dev/null
	$(MAKE) -C third_party/limine/src >/dev/null
	cp third_party/limine/src/COPYING third_party/limine/new/LICENSE
	cp third_party/limine/src/bin/* third_party/limine/new/
	touch $@

limine: third_party/limine/new/limine

kernel:
	cd kernel && cargo build --release

userland:
	cd userland && cargo build --release

# the images of the graphics and wireless drivers, made for this kernel build
kmods: kernel
	python3 tools/mkdrm.py --kernel $(KERNEL) --out build/kmods
	python3 tools/mknvidia.py --kernel $(KERNEL) --out build/kmods
	python3 tools/mkwlan.py --kernel $(KERNEL) --out build/kmods
	python3 tools/mkfbsd.py --kernel $(KERNEL) --out build/kmods

rootfs: userland kmods limine
	FREETNU_EDITION=$(EDITION) python3 tools/build_rootfs.py

iso: limine kernel rootfs
	tools/mkiso.sh

# OpenSSH (on at boot), nginx and server tools preinstalled
iso-server:
	$(MAKE) iso EDITION=server

# KDE Plasma (Wayland), SDDM, PipeWire and the base applications preinstalled
iso-desktop:
	$(MAKE) iso EDITION=kde-desktop

# 64-bit ARM (UEFI) -> build/FreeTNU-<ver>-aarch64-<edition>.iso; needs rustup's
# rust-src and the target aarch64-unknown-none
iso-arm: limine
	tools/karm.sh
	cd userland && cargo build --release --target aarch64-unknown-none
	FREETNU_ARCH=aarch64 FREETNU_EDITION=$(EDITION) python3 tools/build_rootfs.py
	FREETNU_ARCH=aarch64 tools/mkiso.sh

# all three editions (the release set)
isos:
	$(MAKE) iso EDITION=server
	$(MAKE) iso EDITION=kde-desktop
	$(MAKE) iso EDITION=minimal

# universev2 packages for the image (clones github.com/tnuproject/universev2 into universev2/)
universe:
	python3 tools/fetch_universe.py

# the manual: every installed program has a page, the pages are formatted without
# an unknown macro by the formatter of man(1), cross references lead to pages that
# exist; then the unit tests of the formatter (docs/man-pages.md)
check-man:
	python3 tools/check_man.py
	mkdir -p build && rustc --edition 2021 -A dead_code --test tests/man_units.rs -o build/man_units && build/man_units -q

# ISO + signed OTA bundle in build/release (FREETNU_VERSION=x.y.z make release)
release: iso
	python3 tools/mkota.py

run: iso
	$(QEMU) $(QEMU_ARGS)

run-uefi: iso
	$(QEMU) $(QEMU_ARGS) -drive if=pflash,format=raw,readonly=on,file=$(OVMF)

run-headless: iso
	$(QEMU) $(QEMU_ARGS) -display none

clean:
	cd kernel && cargo clean
	cd userland && cargo clean
	rm -rf build
