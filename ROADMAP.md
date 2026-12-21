# FreeTNU roadmap

## Done (0.1.0)

- [x] Hybrid BIOS/UEFI ISO, verbose and quiet boot, rescue entry
- [x] Memory management, paging, per-process address spaces, heap
- [x] Preemptive scheduler, fork/exec/wait, pipes, process groups, ^C
- [x] VFS, devfs, procfs, initramfs, permissions, setuid
- [x] Framebuffer console + serial, PS/2 keyboard, US/IT keymaps
- [x] Native xHCI driver with USB HID boot keyboards (hot-plug, repeat)
- [x] ACPI poweroff/reboot, PCI enumeration
- [x] bootd init + bootctl, login, tsh, coreutils, su/sudo/passwd/useradd
- [x] tpkg (apps → /Applications, legacy → /usr, /bin), local repository
- [x] tnu-update OTA bundles with snapshot and rollback
- [x] tnusnap snapshot/backup/rollback (copy-based on the in-memory FS)
- [x] sysinstall TUI (preview install)

## Done (0.2 development)

- [x] BSD-style TCP/IP stack (IPv4/IPv6, TCP, UDP, ICMP, ARP, SLAAC, DHCP, DNS)
- [x] NIC drivers: virtio-net, e1000/e1000e, RTL8139, RTL8111/8168/8169
- [x] WLAN layer (net80211-style, WPA2-PSK/CCMP) — no chip driver yet
- [x] tpkg over HTTPS with Ed25519-signed indexes; universev2 repository
- [x] tuxjail Linux subsystems (Alpine, Ubuntu), Linux ABI for musl/glibc
- [x] Boot fixes for real hardware: robust TSC calibration, bounded xHCI,
      write-combining framebuffer, black console
- [x] AHCI and NVMe drivers, GPT/MBR partitions, block device nodes
- [x] Real `sysinstall`: GPT, FAT32 ESP, Limine UEFI + BIOS
- [x] On-disk root filesystem: ext3 with JBD2 journal, lazy loading, copy-on-write
      file data, automatic conversion of 0.2 A/B root images
- [x] X11: evdev input, PS/2 + USB HID mice, ptys, COW fork, display ownership
- [x] `ktrace` syscall tracer, QEMU test harness (`tools/qemu_script.py`)
- [x] WiFi: `wifi` utility, BSD device database (FreeBSD/OpenBSD/NetBSD),
      simulated WPA2/open APs, autoconnect at boot
- [x] `mail`: local delivery, SMTP/IMAP through curl
- [x] Open source release under BSD-2-Clause

## Done (0.3)

- [x] Intel Wi-Fi 6/6E (iwx) on real hardware: scan, WPA2, 2.4/5 GHz,
      A-MSDU, reliable DHCP and autoconnect at boot, SNTP time sync
- [x] Desktop: KDE Plasma 6 (Wayland), SDDM, Firefox, Dolphin, Konsole,
      System Settings; NetworkManager, UPower and logind D-Bus services
- [x] invidio: GPU identification, Intel backlight (PWM and OLED DPCD),
      NVIDIA Optimus power-down, Mesa/Vulkan installation
- [x] ACPI AML interpreter, batteries, AC, lid, buttons, ASUS WMI hotkeys,
      keyboard backlight; I2C HID precision touchpads
- [x] Intel HD Audio with an ALSA interface (PCM, controls, timers), SysV IPC,
      PipeWire and plasma-pa
- [x] USB hubs, USB mass storage, FAT12/16/32 read-write and ext2/3 read-only
      volumes, automount of USB sticks on /media
- [x] AVX/AVX-512 for programs (XSAVE context switching)

## Next milestones

1. **SMP and interrupts**: bring up the other CPUs, per-CPU run queues,
   IOAPIC/MSI-X for NVMe, xHCI, network and audio, TSC-deadline timers.
2. **Page cache**: partial file loading instead of whole-file buffering;
   ext4 extents and htree directories (read/write); exFAT.
3. **GPU acceleration**: a DRM driver for Intel Xe (i915-class) with Mesa iris;
   later NVIDIA through nouveau-class modesetting.
4. **More Wi-Fi chips**: iwm (older Intel), rtwn (Realtek), athn (Atheros),
   run (MediaTek) from the BSDs; HT/VHT/HE rates and aggregation.
5. **Power management**: suspend to RAM (S3/s2idle), CPU frequency scaling,
   runtime PM for PCI devices.
6. **Bluetooth** (HCI over USB) and USB audio/webcams (UVC).
7. **Hardening**: KASLR, SMAP, stack canaries, W^X audits.
8. **TNUFS**: a copy-on-write filesystem with checksums and O(1) snapshots
   for `tnusnap` and `tnu-update`.
