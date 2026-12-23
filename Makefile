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
KERNEL    := kernel/target/x86_64-unknown-none/release/freetnu
QEMU_ARGS := -M q35 -m $(QEMU_MEM) -cdrom $(ISO) -serial stdio -no-reboot \
             -device qemu-xhci -device usb-kbd

.PHONY: all kernel kmods userland rootfs iso iso-server iso-desktop isos release universe run run-uefi run-headless clean limine

all: iso

third_party/limine/limine:
	git clone https://github.com/limine-bootloader/limine --branch=$(LIMINE_TAG) --depth=1 third_party/limine
	$(MAKE) -C third_party/limine

kernel:
	cd kernel && cargo build --release

userland:
	cd userland && cargo build --release

# the graphics drivers' images, made for this kernel build
kmods: kernel
	python3 tools/mkdrm.py --kernel $(KERNEL) --out build/kmods

rootfs: userland kmods
	FREETNU_EDITION=$(EDITION) python3 tools/build_rootfs.py

iso: third_party/limine/limine kernel rootfs
	tools/mkiso.sh

# OpenSSH (on at boot), nginx and server tools preinstalled
iso-server:
	$(MAKE) iso EDITION=server

# KDE Plasma (Wayland), SDDM, PipeWire and the base applications preinstalled
iso-desktop:
	$(MAKE) iso EDITION=kde-desktop

# all three editions (the release set)
isos:
	$(MAKE) iso EDITION=server
	$(MAKE) iso EDITION=kde-desktop
	$(MAKE) iso EDITION=minimal

# universev2 packages for the image (clones github.com/tnuproject/universev2 into universev2/)
universe:
	python3 tools/fetch_universe.py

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
