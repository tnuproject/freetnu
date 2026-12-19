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

## Next milestones

1. **Storage**: interrupt/MSI-driven I/O, block cache, USB mass storage.
2. **Filesystems**: page cache with partial file loading (no whole-file
   buffering), extents and htree directories (ext4 read/write), then TNUFS: a
   copy-on-write B-tree filesystem with subvolumes, checksums, O(1) snapshots
   and send/receive backups for `tnusnap` and `tnu-update`.
3. **WiFi chip drivers**: iwx (Intel Wi-Fi 6/6E) is ported and needs testing on
   real hardware, then HT/VHT/HE rates and aggregation; next iwm (Intel), rtwn
   (Realtek), athn/ath (Atheros) and run (Ralink/MediaTek) from the BSDs, with
   firmware packages in universev2.
4. **LinuxKPI layer**: run Linux kernel drivers (audio via ALSA drivers, DRM/KMS
   GPUs, iwlwifi/ath WiFi) inside FreeTNU.
5. **Interrupts and SMP**: LAPIC/IOAPIC, MSI-X, HPET/TSC-deadline, per-CPU
   scheduler run queues.
6. **Network**: igc/ixgbe drivers, native TLS, OTA servers for `tnu-update`.
7. **USB**: hubs, USB mass storage; MSI-driven event rings.
8. **Processes**: demand paging, mmap, full POSIX
   signals with handlers, job control (`fg`/`bg`/^Z), threads.
9. **Hardening**: KASLR, user-copy guards (SMAP), stack canaries, W^X audits.
10. **Desktop (Wayland/KDE)**: done: DRM/KMS over the boot framebuffer,
    memfd/timerfd/signalfd/inotify, tnu-logind, KWin, Plasma 6, SDDM setup.
    Next: Firefox and SDDM login verified end to end, uevents, GPU
    acceleration (see docs/desktop-kde-wayland.md).
