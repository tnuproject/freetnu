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
- [x] Real `sysinstall`: GPT, FAT32 ESP, Limine UEFI + BIOS, A/B root images

## Next milestones

1. **Storage**: interrupt/MSI-driven I/O, block cache, USB mass storage.
2. **TNUFS on disk** (replaces the A/B root images): a copy-on-write B-tree filesystem with subvolumes
   (`@`, `@home`, `@snapshots`), checksums, O(1) snapshots and send/receive
   backups. `tnusnap` and `tnu-update` will move to native CoW snapshots.
3. **LinuxKPI layer**: run Linux kernel drivers (audio via ALSA drivers, DRM/KMS
   GPUs, iwlwifi/ath WiFi) inside FreeTNU.
4. **Interrupts and SMP**: LAPIC/IOAPIC, MSI-X, HPET/TSC-deadline, per-CPU
   scheduler run queues.
5. **Network**: igc/ixgbe drivers, native TLS, OTA servers for `tnu-update`.
6. **USB**: hubs, USB mass storage, HID mice; MSI-driven event rings.
7. **Processes**: copy-on-write fork, demand paging, mmap, full POSIX
   signals with handlers, job control (`fg`/`bg`/^Z), threads.
8. **Hardening**: KASLR, user-copy guards (SMAP), stack canaries, W^X audits.
9. **Desktop**: a GOP framebuffer compositor and an input event subsystem.
