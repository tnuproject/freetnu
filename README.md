# FreeTNU

FreeTNU is a Unix-like x86_64 kernel and base system written in Rust (`no_std`).
It boots from a hybrid BIOS/UEFI ISO through Limine and starts its own init,
`bootd`. Then you get a login prompt, a bash-like shell (`tsh`), a full coreutils
set, the `tpkg` package manager, the `tnu-update` OTA updater, `tnusnap`
snapshots and the `sysinstall` TUI installer.

Release: **0.1.0 "Genesis"** (0.2 in development).

FreeTNU is open source under the [BSD-2-Clause license](LICENSE)
(see [NOTICE.md](NOTICE.md) for third-party parts and
[CONTRIBUTING.md](CONTRIBUTING.md) to contribute).

- Source: <https://github.com/tnuproject/freetnu>
- Package repository: <https://github.com/tnuproject/universev2>

Documentation: [WiFi](docs/wifi.md) · [Mail](docs/mail.md) ·
[X11 desktop](docs/x11.md) · [KDE Plasma / Wayland status](docs/desktop-kde-wayland.md) ·
[OTA updates and releases](docs/ota.md) · [Testing with QEMU](docs/testing.md)

Download: ISO images and OTA bundles are on the
[releases page](https://github.com/tnuproject/freetnu/releases), built by
GitHub Actions from every `vX.Y.Z` tag.

## Building

Requirements (macOS/Homebrew or Linux): Rust stable with the
`x86_64-unknown-none` target, `qemu`, `xorriso`, `python3`, `git`, `make`, and
`zig` (used as a cross C compiler for the Linux build of the `limine` tool that
`sysinstall` runs for BIOS installs, and for the universev2 doomgeneric port).

```bash
rustup target add x86_64-unknown-none
make universe     # clone universev2 into universev2/ and fetch the packages the image needs
make iso          # -> build/freetnu.iso
make run          # QEMU, BIOS, serial on stdio
make run-uefi     # QEMU, UEFI (OVMF)
```

The first `make` clones the Limine binary release (pinned, v9.6.7) into
`third_party/limine`. `FREETNU_VERSION=0.2.0 make release` also builds the OTA
bundle and the signed manifest in `build/release/` (see [docs/ota.md](docs/ota.md)).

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
(mount an installed ext3 root), `noconvert` (keep a 0.2 root image for this boot).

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

The installed root is a real on-disk filesystem: the `FreeTNU` partition is
formatted as **ext3** (4 KiB blocks, JBD2 journal) and mounted as `/` by the
kernel. Directories and files are read from disk when first used, so the size
of the system is limited by the disk, not by RAM. Changes are committed as one
journaled transaction every 3 seconds (`autosync`), on `sync`/`fsync` and at
shutdown; changed file data goes to new blocks first (copy-on-write), so after a
power cut every file is either its old or its new version and the filesystem is
consistent after journal replay. `/tmp`, `/run`, `/dev`, `/proc` and `/sys` stay
in RAM. Linux and e2fsprogs (`e2fsck`, `debugfs`) can read and check the
partition. Systems installed with FreeTNU 0.2 (A/B root images) are converted
to ext3 automatically at their first boot with the new kernel. Details:
[docs/rootfs.md](docs/rootfs.md). `cat /proc/rootimage` shows the state.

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
tools/      build_rootfs.py (initramfs), mkiso.sh, mkota.py (OTA bundle), fetch_universe.py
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
  `/proc/partitions`, journaled ext3 root filesystem on disk (`root=`)
- Network: BSD-style stack (ifnet, ARP, IPv4, IPv6 + SLAAC, ICMP/ICMPv6, UDP,
  TCP with retransmission and congestion control, routing table, AF_UNIX,
  `SIOC*` ioctls, `/proc/net/*`), an net80211-style WLAN layer (WPA2-PSK/CCMP)
- Linux x86_64 ABI: unmodified musl and glibc binaries (Alpine packages,
  `tuxjail` distributions) run directly
- WiFi: device database generated from the FreeBSD, OpenBSD and NetBSD driver
  match tables (1462 PCI/USB/SDIO IDs, 42 drivers; `/proc/wlandevs`), plus
  `wlsim`, a simulated radio with WPA2 and open access points for testing
- X11 support: evdev (`/dev/input/event*`), PS/2 and USB HID mice, Unix98 ptys
  (`/dev/ptmx`, `/dev/pts/N`), copy-on-write `fork`, framebuffer display
  ownership, sysfs nodes for the Xorg fbdev driver
- `ktrace`: built-in syscall tracer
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
- `tnu-update`: OTA system updates from the GitHub releases (`tnu-update check`,
  `sudo tnu-update apply`). Bundles are Ed25519-signed; it takes a snapshot
  first, updates the kernel on the EFI partition of installed systems (keeping
  the previous kernel as a boot entry) and supports rollback and history.
- `tnusnap`: snapshots, backups and rollback of the system trees.
- `sysinstall`: installer for NVMe/SATA disks (TUI or `--auto`), see above.
- Network tools: `ifconfig`, `route`, `dhclient`, `ping`/`ping6`,
  `netstat`, `arp`, `host`/`nslookup`, `nc`, `httpget`.
- `wifi`: WiFi utility (`wifi scan`, `wifi connect <ssid>`, saved networks,
  autoconnect at boot, `wifi hw` for chip lookup). See [docs/wifi.md](docs/wifi.md).
- `mail` / `mailx`: mail client for the shell. Local mail between users
  (`/var/mail`, setuid `mail.local`), and SMTP sending / IMAP fetching for
  external accounts (`mail setup`). See [docs/mail.md](docs/mail.md).
- `tuxjail`: Linux subsystem manager. `tuxjail install alpine|ubuntu` creates a
  Linux root, `tuxjail shell`, `tuxjail pkg add <pkg>`, and `tuxjail export <cmd>` /
  `tuxjail export-apps` make Linux programs available in the main system.

## Package repository: universev2

The default `tpkg` source is `https://github.com/tnuproject/universev2` (suite
`stable`). The signed index lives in git (`dists/stable/Packages` +
`Packages.sig`, Ed25519) and the `.tpkg` files are GitHub Release assets (tag
`stable-x86_64`). Its sources are a separate repository; clone it into
`universev2/` (git-ignored here) to build the image with its packages
(`make universe`) or to rebuild the repository (`python3 universev2/tools/build.py`,
about 290 packages: xorg, nano, doomgeneric, git, curl, wget, bash, python3,
gcc, firefox, tuxjail and more). Its signing secret `keys/universev2.key` is
git-ignored and must never be published.

## Status

See [ROADMAP.md](ROADMAP.md). Known limitations:

- Root filesystem: a file that is open (or was written and not yet committed)
  is held whole in RAM, so a single file cannot be larger than free memory;
  clean files are dropped from memory again when the cache is over budget.
  No extents, htree directories or ACLs/xattrs (ext3 subset, see
  [docs/rootfs.md](docs/rootfs.md)).
- WiFi: the 802.11/WPA2 stack, the `wifi` tool and the device database are
  complete and tested end to end on the simulated radio (`wlansim` boot entry).
  Real chips are recognized and reported (which BSD driver supports them and
  which firmware they need). Intel Wi-Fi 6/6E (AX200, AX201, AX210, AX211,
  9560) has a native driver ported from OpenBSD's iwx (its firmware,
  `iwx-firmware`, is preinstalled), not yet tested on real hardware; see [docs/wifi.md](docs/wifi.md).
  Other chips cannot connect yet: use Ethernet or a USB/PCIe Ethernet adapter.
- Audio and GPU acceleration: none natively. Reusing Linux drivers needs a future
  LinuxKPI-style compatibility layer in the kernel. `tuxjail` runs Linux user-space,
  not Linux kernel drivers.
- X11 works with twm, xterm, xclock and xeyes on the framebuffer (`startx`).
  KDE Plasma 6 runs on Wayland (KWin, software rendering, no GPU
  acceleration). `make iso-desktop` builds an ISO with Plasma, SDDM and
  Firefox preinstalled (needs 8 GB of RAM live), see
  [docs/desktop-kde-wayland.md](docs/desktop-kde-wayland.md).
- `tpkg update` reaches universev2 online once the index is pushed and the
  `.tpkg` assets are uploaded to the `stable-x86_64` release. The ISO's offline
  repository and mirrors always work.
- Single CPU, polled disk/NIC I/O.
