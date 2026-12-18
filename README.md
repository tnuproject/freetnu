# FreeTNU

FreeTNU is a Unix-like x86_64 kernel and base system written in Rust (`no_std`).
It boots from a hybrid BIOS/UEFI ISO through Limine and starts its own init,
`bootd`. Then you get a login prompt, a bash-like shell (`tsh`), a full coreutils
set, the `tpkg` package manager, the `tnu-update` OTA updater, `tnusnap`
snapshots and the `sysinstall` TUI installer.

Release: **0.1.0 "Genesis"**.

## Building

Requirements (macOS/Homebrew or Linux): Rust stable with the
`x86_64-unknown-none` target, `qemu`, `xorriso`, `python3`, `git`, `make`, and
`zig` (used as a cross C compiler for the Linux build of the `limine` tool that
`sysinstall` runs for BIOS installs, and for the universev2 doomgeneric port).

```bash
rustup target add x86_64-unknown-none
make iso          # -> build/freetnu.iso
make run          # QEMU, BIOS, serial on stdio
make run-uefi     # QEMU, UEFI (OVMF)
```

The first `make` clones the Limine v9 binary release into `third_party/limine`.

## Writing to a USB stick (real hardware)

```bash
sudo dd if=build/freetnu.iso of=/dev/sdX bs=4M status=progress && sync
```

On macOS use `/dev/rdiskN` (find it with `diskutil list`). The ISO boots in both
legacy BIOS and UEFI mode. Secure Boot must be disabled.

## Boot menu

| Entry | Kernel command line |
|---|---|
| Live (verbose) | `init=/sbin/bootd keymap=us` |
| Live (Italian keyboard) | `keymap=it` |
| Live (quiet) | `quiet` |
| Rescue shell | `init=/bin/tsh` |
| Safe mode | `noxhci`: skip the native USB driver and keep the firmware's PS/2 emulation |

Other useful options: `nodisk` (skip the AHCI/NVMe drivers), `xhci_budget=MS`
(how long USB enumeration may delay the boot, default 2500 ms; slower ports are
probed in the background after boot), `root=PARTUUID=...|PARTLABEL=...|/dev/sdXN`
(boot an installed root image).

## Installing to a disk (NVMe, SATA SSD, HDD)

`sudo sysinstall` (TUI) or, non-interactively:

```bash
sudo sysinstall --list
sudo sysinstall --auto /dev/nvme0n1 --user alice --password secret --root-password secret2 \
     [--hostname box] [--keymap it] [--uefi-only]
```

The installer writes a GPT (BIOS boot 1 MiB for legacy BIOS, EFI System 300 MiB
FAT32, `FreeTNU` root), copies Limine (`BOOTX64.EFI`, `limine-bios.sys`, then
`limine bios-install` for BIOS machines), the kernel and a recovery image to the
ESP, and writes the system plus your configuration to the root partition.

How the installed root works today: `/` still lives in RAM, as on the live
system. The root partition holds two image slots (A/B) and a header written twice.
At boot the kernel unpacks the newest valid slot. `sync`, the `autosync` service
(every 2 minutes when something changed) and every shutdown/reboot write the tree
to the other slot and then flip the header. A power cut therefore loses at most
the last unsaved changes, never the whole system. `cat /proc/rootimage` shows the
state. A real on-disk filesystem (TNUFS) is still on the roadmap.

Firmware settings: SATA mode must be **AHCI** (not RAID/RST) and **Intel VMD must
be off**, otherwise the disks are hidden from the OS (the kernel log says so).
Secure Boot must be off.

## Real hardware notes

- Boot time: the TSC is calibrated from CPUID leaf 15h, then from a bounded PIT
  measurement, then from CPUID 16h. Older builds could spin forever on machines
  whose PIT calibration failed, which is why only safe mode worked.
- USB: xHCI enumeration has a global time budget and shorter per-command timeouts.
  Ports that are not done in time are probed from the timer after boot.
- The framebuffer is mapped write-combining (PAT) and scrolling is batched from a
  RAM shadow buffer, so a verbose boot no longer crawls on real GPUs.
- Ethernet: Intel e1000/e1000e/igb-class (`em`), Realtek RTL8111/8168/8169 (`re`),
  RTL8139 (`rl`), virtio-net (`vtnet`). There is no native WiFi chip driver yet
  (see Status).

## Logging in

| User | Password | Notes |
|---|---|---|
| `liveuser` | *(none)* | in `wheel`, can use `sudo` |
| `root` | `freetnu` | |

## Layout

```
kernel/     Rust kernel (arch, mm, drivers, fs, proc, syscalls)
userland/   libtnu runtime and every userspace program
rootfs/     static files for the root filesystem (/etc, ...)
boot/       limine.conf
tools/      build_rootfs.py (initramfs, tpkg repo, OTA bundle), mkiso.sh
```

## Kernel highlights

- Limine protocol (base revision 3), higher-half kernel, HHDM, NX/SMEP/UMIP/WP
- Preemptive round-robin scheduler (1 kHz PIT, TSC timekeeping); per-process
  address spaces; `fork`/`execve`/`wait4`; ELF64 loader; `#!` scripts; setuid
- SYSCALL/SYSRET entry using Linux x86_64 syscall numbers, plus FreeTNU
  extensions (500+)
- VFS with devfs, procfs, symlinks, hard links, Unix permissions; ustar initramfs
- TTY line discipline (canonical/raw, echo, ^C → SIGINT to the foreground group)
- Storage: AHCI (SATA SSD/HDD) and NVMe drivers (polled, bounded timeouts), GPT
  and MBR partitions as `/dev/sdXN` and `/dev/nvmeXnYpN`, `BLK*` ioctls,
  `/proc/partitions`, A/B persistent root images (`root=`)
- Network: BSD-style stack (ifnet, ARP, IPv4, IPv6 + SLAAC, ICMP/ICMPv6, UDP,
  TCP with retransmission and congestion control, routing table, AF_UNIX,
  `SIOC*` ioctls, `/proc/net/*`), an net80211-style WLAN layer (WPA2-PSK/CCMP)
- Linux x86_64 ABI: unmodified musl and glibc binaries (Alpine packages,
  `tuxjail` distributions) run directly
- Drivers: framebuffer console with ANSI/VT100 support, serial, PS/2 keyboard,
  **native xHCI + USB HID boot-keyboard** (BIOS handoff, hot-plug, typematic
  repeat; works on machines without i8042), ACPI poweroff/reboot, PCI, RTC
- Keymaps: `us`, `it` (`loadkeys`, `keymap=` on the command line)

## Userspace

- `bootd`: PID 1. Runs services from `/etc/bootd/services/*.service`
  (simple/oneshot, restart policies, user), manages tmpfiles and orderly
  shutdown. Controlled with `bootctl` (`list|status|start|stop|restart|enable|disable|poweroff|reboot`).
- `tsh`: bash-like shell with pipelines, redirections, `&&`/`||`, `if/for/while/until`,
  functions, aliases, `$(...)`, globbing, history, tab completion, `~/.tshrc`.
- coreutils: one multi-call binary with more than 100 commands (`ls cat grep find sort tar ps top less ...`).
- `su`, `sudo`, `passwd`, `useradd`, `userdel`
- `tpkg`: an APT-like package manager. App packages (`.tpkg` type `app`) go to
  `/Applications/<Name>`. "Legacy" POSIX packages go into `/usr`, `/bin` and so on.
  It resolves dependencies, verifies SHA-256 checksums and can take an automatic snapshot.
- `tnu-update`: OTA system updates (`.tnuup` bundles). It takes a snapshot before
  applying an update and supports rollback and history.
- `tnusnap`: snapshots, backups and rollback of the system trees.
- `sysinstall`: installer for NVMe/SATA disks (TUI or `--auto`), see above.
- Network tools: `ifconfig`, `route`, `dhclient`, `wlanctl`, `ping`/`ping6`,
  `netstat`, `arp`, `host`/`nslookup`, `nc`, `httpget`.
- `tuxjail`: Linux subsystem manager. `tuxjail install alpine|ubuntu` creates a
  Linux root, `tuxjail shell`, `tuxjail pkg add <pkg>`, and `tuxjail export <cmd>` /
  `tuxjail export-apps` make Linux programs available in the main system.

## Package repository: universev2

The default `tpkg` source is `https://github.com/tnuproject/universev2` (suite
`stable`). The signed index lives in git (`dists/stable/Packages` +
`Packages.sig`, Ed25519) and the `.tpkg` files are GitHub Release assets (tag
`stable-x86_64`). The repository sources are in [`universev2/`](universev2/);
`python3 universev2/tools/build.py` rebuilds it (about 290 packages: xorg, nano,
doomgeneric, git, curl, wget, bash, python3, gcc, firefox, tuxjail and more).
The signing secret `universev2/keys/universev2.key` is git-ignored and must never
be published.

## Status

See [ROADMAP.md](ROADMAP.md). Known limitations:

- The installed root is a RAM tree saved to A/B images (see above), not yet a
  real on-disk filesystem. Very large installs are limited by RAM.
- WiFi: the 802.11/WPA2 layer exists, but there is no driver for a real WiFi chip
  yet. Use Ethernet or a supported USB/PCIe Ethernet adapter.
- Audio and GPU acceleration: none natively. Reusing Linux drivers needs a future
  LinuxKPI-style compatibility layer in the kernel. `tuxjail` runs Linux user-space,
  not Linux kernel drivers.
- Xorg and Firefox install from universev2, but X still lacks input drivers and
  needs more kernel interfaces (evdev, DRM). Both are experimental.
- universev2 is ready locally but must be pushed to GitHub (index in git, assets in
  the `stable-x86_64` release) before `tpkg update` can reach it online. Until
  then the ISO's offline repository and mirrors work.
- Single CPU, polled disk/NIC I/O.
