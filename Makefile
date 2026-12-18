# FreeTNU build system
QEMU      ?= qemu-system-x86_64
QEMU_MEM  ?= 1G
OVMF      ?= $(firstword $(wildcard /opt/homebrew/share/qemu/edk2-x86_64-code.fd /usr/share/qemu/edk2-x86_64-code.fd /usr/share/OVMF/OVMF_CODE.fd))
ISO       := build/freetnu.iso
KERNEL    := kernel/target/x86_64-unknown-none/release/freetnu
QEMU_ARGS := -M q35 -m $(QEMU_MEM) -cdrom $(ISO) -serial stdio -no-reboot \
             -device qemu-xhci -device usb-kbd

.PHONY: all kernel userland rootfs iso run run-uefi run-headless clean limine

all: iso

third_party/limine/limine:
	git clone https://github.com/limine-bootloader/limine --branch=v9.x-binary --depth=1 third_party/limine
	$(MAKE) -C third_party/limine

kernel:
	cd kernel && cargo build --release

userland:
	cd userland && cargo build --release

rootfs: userland
	python3 tools/build_rootfs.py

iso: third_party/limine/limine kernel rootfs
	tools/mkiso.sh $(ISO)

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
