<div align="center">

# FreeTNU

**A Unix-like operating system for x86_64 and 64-bit ARM, written from scratch in Rust.**

Its own kernel speaks the Linux system call ABI, so unmodified Linux programs
run on it, from `bash` and `curl` to KDE Plasma 6 and Firefox.

[![build-and-release](https://github.com/tnuproject/freetnu/actions/workflows/release.yml/badge.svg)](https://github.com/tnuproject/freetnu/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/tnuproject/freetnu?sort=semver)](https://github.com/tnuproject/freetnu/releases)
[![License: BSD-2-Clause](https://img.shields.io/badge/license-BSD--2--Clause-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/kernel-Rust%20no__std-orange)
![Arch](https://img.shields.io/badge/arch-x86__64%20%7C%20aarch64-lightgrey)

[Website](https://tnuproject.github.io/freetnu/) ·
[Documentation](https://tnuproject.github.io/freetnu/docs/) ·
[Download](https://github.com/tnuproject/freetnu/releases) ·
[Quick start](#quick-start) ·
[Hardware](#hardware-support) ·
[Documentation](#documentation) ·
[Building](#building-from-source) ·
[Roadmap](ROADMAP.md)

<img src="docs/screenshots/kde-installer.png" alt="The FreeTNU installer on the KDE Plasma 6 desktop" width="80%">

</div>

---

## Highlights

| | |
|---|---|
| 🦀 **Rust kernel** | ~50k lines of `no_std` Rust. Higher-half kernel booted by Limine (BIOS and UEFI), preemptive scheduler, copy-on-write `fork`, NX/SMEP/UMIP. |
| 🐧 **Linux ABI** | Linux x86_64 syscall numbers and semantics (epoll, futex, ptrace, seccomp filters, mount, user and process namespaces, SysV and POSIX IPC, Unix sockets…). Unmodified glibc and musl binaries run directly, 32-bit (i386) ones included. |
| 🖥️ **Desktop** | KDE Plasma 6 on Wayland (KWin), SDDM, Firefox, Dolphin, Konsole and System Settings, with a graphical installer and system updates in System Settings. Hyprland, Sway, i3, bspwm, Xfce and others are a `desktop-install` away. Network, battery, volume and brightness work in the system tray. |
| 📶 **Networking** | BSD-style TCP/IP stack (IPv4/IPv6, TCP with congestion control, DHCP, DNS, SNTP). OpenBSD's wireless stack with its 22 PCI and the USB Wi-Fi drivers, and all its PCI Ethernet drivers. NetworkManager D-Bus API for Plasma. |
| 🔊 **Sound** | Intel HD Audio driver with a native ALSA interface: playback, microphone/line-in capture, controls, timers, headphone-jack switching. PipeWire, WirePlumber and `plasma-pa` on the desktop. |
| 💻 **Laptops** | Battery percentage, time left and health, charge limit and power profiles (ASUS), sleep and lid settings in Plasma ([guide](docs/laptops.md)). ACPI AML interpreter: AC, lid, power button, Fn hotkeys, keyboard backlight. I2C HID precision touchpads (multitouch through libinput). Panel backlight for both LCD and OLED. |
| 💾 **Storage** | NVMe, AHCI/SATA, eMMC and SD cards, USB mass storage (including behind hubs) and VirtIO disks. Journaled ext3/ext4 root filesystem with extents, a page cache, extended attributes and POSIX ACLs. USB sticks and external disks are mounted automatically. |
| ⚙️ **SMP** | All CPUs run programs in parallel; USB and network interrupts arrive through PCI MSI/MSI-X. |
| 📦 **Packages and updates** | `tpkg` with Ed25519-signed repositories ([universev2](https://github.com/tnuproject/universev2), 1380+ packages: Visual Studio Code (VSCodium), GCC, Rust/Cargo, OpenJDK 21/25, VLC, mpv, Prism Launcher, a PaperMC server, nginx, Apache, MariaDB, PostgreSQL, Redis, OpenSSH…). Signed OTA updates with snapshots and rollback (`tnu-update`, `tnusnap`). `.tpkg` files and AppImages open with a double click or as `./NAME`. |

## Quick start

1. **Download** an ISO from the
   [releases page](https://github.com/tnuproject/freetnu/releases). Every
   release comes in three editions, named `FreeTNU-<version>-x86_64-<edition>.iso`:

   | Edition | What it has | Size |
   |---|---|---|
   | `minimal` | the base system: text console, `tpkg`, Wi-Fi, installer | ~50 MB |
   | `server` | minimal + OpenSSH (sshd on at boot), nginx, rsync, tmux, htop, git, cron… | ~120 MB |
   | `kde-desktop` | minimal + KDE Plasma on Wayland, SDDM, Firefox, PipeWire, graphical installer | ~1 GB |

   They are hybrid BIOS/UEFI images. For 64-bit ARM (new, UEFI only) there are
   `minimal` and `server`, `FreeTNU-<version>-aarch64-<edition>.iso`: see
   [FreeTNU on ARM](docs/arm64.md).
2. **Write it to a USB stick.** On macOS use `/dev/rdiskN` (find it with
   `diskutil list`). Turn Secure Boot off in the firmware.
   ```bash
   sudo dd if=FreeTNU-<version>-x86_64-<edition>.iso of=/dev/sdX bs=4M status=progress && sync
   ```
   On Windows use a program that writes the image as it is and checks it
   afterwards, such as balenaEtcher (in Rufus choose "DD Image mode"). A
   download with the right SHA-256 says nothing about the stick: this compares
   what is really on it and prints nothing when it is the same.
   ```bash
   sudo cmp -n "$(stat -c %s FreeTNU-<version>-x86_64-<edition>.iso)" FreeTNU-<version>-x86_64-<edition>.iso /dev/sdX
   ```
3. **Boot it.** Log in as `liveuser` (no password) or `root` (password `freetnu`).
4. **Connect to Wi-Fi.**
   ```bash
   sudo wifi scan
   sudo wifi connect "MyNetwork"     # asks for the passphrase, remembered for autoconnect
   ```
5. **Install to a disk** (NVMe, SATA, eMMC, or a virtual machine's VirtIO disk). The installer creates a GPT, an ESP and
   an ext4-extent root partition (with the ext3 journal).
   ```bash
   sudo sysinstall
   ```
   [Its menus and unattended installations](docs/install.md). The installed system keeps nothing of the live medium: no live user, no
   installer, no "live system" notices.
6. **Install a desktop** on a minimal or server install. The command asks
   which one, and removes it again too. The kde-desktop edition has KDE already.
   ```bash
   sudo tpkg update && sudo tpkg install desktop-install
   sudo desktop-install
   ```
7. **Run servers.** Choose what the computer does; packages, services and
   first configuration follow (`sudo tnu-setup` shows menus):
   ```bash
   sudo tnu-setup server --roles ssh,web,database,php
   tnu-setup status
   bootctl list
   ```
8. **Keep it up to date.** Updates are signed OTA bundles. A snapshot is taken
   first, and the previous kernel stays in the boot menu.
   ```bash
   tnu-update check
   sudo tnu-update apply
   ```

## Screenshots

| SDDM | Plasma 6 and the installer | KWin + foot | X11 (twm) |
|---|---|---|---|
| <img src="docs/screenshots/sddm-greeter.png" width="200"> | <img src="docs/screenshots/kde-installer.png" width="200"> | <img src="docs/screenshots/kwin-wayland-foot.png" width="200"> | <img src="docs/screenshots/x11-twm-xterm.png" width="200"> |

## Hardware support

| Area | Supported |
|---|---|
| **CPU** | x86_64 with SSE2. AVX/AVX-512 state is saved with XSAVE. SMP: every CPU runs user programs (the kernel itself is serialized by one lock). 64-bit ARM with UEFI and ACPI: tried in virtual machines only, no graphics drivers and no desktop yet ([what works](docs/arm64.md)). |
| **Firmware** | BIOS and UEFI (Limine). ACPI: poweroff, reboot, AML namespace, EC queries. |
| **Graphics** | Native resolution through the firmware framebuffer, drawn by the CPU (Mesa llvmpipe/lavapipe). The kde-desktop edition also has the Intel (i915), Radeon and AMDGPU kernel drivers, from OpenBSD's port of Linux's: they are **new and not tested on real hardware yet**. If one hangs, or nobody logs in after its first start, the next boot leaves it off; *Safe graphics* in the boot menu does too. For NVIDIA GPUs from Turing (GTX 16, RTX 20) on there are NVIDIA's open kernel modules, installed by invidio together with NVIDIA's libraries: they load and look for the card in a simulation, and have **never run on a real one**; drawing on the laptop's panel through them (PRIME) is not there yet. See [invidio](https://github.com/tnuproject/invidio). |
| **Backlight** | Intel PCH PWM (LCD) and eDP AUX DPCD (OLED). ACPI `_BCM` and brightness hotkeys. |
| **Storage** | NVMe, also behind Intel VMD (RST), AHCI (SATA SSD/HDD), in Intel's RAID mode too, IDE (PATA, and SATA in the firmware's IDE mode), UFS, eMMC (up to HS200) and SD card readers on PCI (SDHCI, and Realtek's RTS52xx with OpenBSD's driver), USB mass storage (bulk-only SCSI), virtio-blk and virtio-scsi disks. RAID, SAS and SCSI adapters with OpenBSD's drivers: LSI/Broadcom MegaRAID and Fusion-MPT, HP Smart Array, Areca, AMI, 3ware, Adaptec, Symbios, VMware's paravirtual one; seven of them only compiled, the others tried in QEMU. GPT and MBR partitions. |
| **CD, DVD, Blu-ray** | Drives on SATA, IDE, USB and virtio: discs with ISO 9660 (Joliet, Rock Ridge) and UDF are mounted and read, `eject` opens the drawer. No burning. |
| **Filesystems** | ext3/ext4 root (JBD2 journal, extents, htree directories, page cache for large files, xattrs and POSIX ACLs). FAT12/16/32 and exFAT volumes read-write with long names; ext2/ext3/ext4 and NTFS volumes (USB disks, other partitions) read-write. Btrfs (subvolumes, zlib, LZO and zstd, checksums, all RAID levels, with a disk missing too) and XFS (versions 4 and 5) read-only. Swap on partitions and files. |
| **USB** | xHCI (USB 2/3, MSI-X), and the older EHCI, OHCI and UHCI; hubs at any depth, HID keyboards and mice, mass storage, hot-plug. Serial adapters and modems (FTDI, Prolific, CP210x, CH340, boards with CDC ACM…) as `/dev/ttyUSB0` and `/dev/ttyACM0`. Every other device is reachable from user space through usbfs (`/dev/bus/usb`, libusb): fingerprint readers (libfprint/fprintd), `lsusb`, pyusb… |
| **USB audio** | Headsets, microphones, speakers and converters (USB audio class 1 and 2), each as a sound card of its own, with their volume buttons. Tested with a simulated device, not with real ones yet. |
| **Bluetooth** | Keyboards, mice, headphones with their buttons, headsets with a microphone, files to and from a phone (classic and Low Energy, secure pairing, A2DP music and HFP speech at 16 kHz through PipeWire), from KDE or with `bluetooth`. A stack of our own in Rust, `tnu-btd`. Controllers on USB of Intel (Wireless 7260 to BE211), Realtek, MediaTek, Qualcomm, Atheros and Broadcom, and dongles. Tested with simulated controllers and devices, not with real ones yet. |
| **Sound** | Intel HD Audio codecs: speakers, headphones, line and microphone jacks. The microphones in the lid of Intel laptops (Cannon Lake to Raptor Lake), which are behind the audio DSP: the kernel loads the Sound Open Firmware (package `sof-firmware`, in kde-desktop) and takes their sound. The DSP part is tested against a simulated one, not on a real laptop yet. |
| **Printers and scanners** | With the package `printing`: IPP over USB and on the network (AirPrint, IPP Everywhere) without drivers, older ones with CUPS's, scanners with SANE. They set themselves up. Tested with simulated printers, not with real ones yet. |
| **Webcams** | USB cameras (UVC 1.0 to 1.5: YUYV, NV12, MJPEG, H.264, infrared) as `/dev/video*` with the V4L2 interface. Tested with a simulated camera and Firefox, not with a real one yet. |
| **Input** | PS/2 keyboard and mouse, USB HID, I2C HID touchpads (Windows Precision → Linux multitouch), touch screens and pens, game controllers (Xbox 360 and One, and those that are ordinary HID devices), `/dev/uinput`. Controllers, pens and touch screens were tried with simulated ones only. All FreeBSD console keymaps (`keymap=`, chosen in the installer). |
| **Wi-Fi** | OpenBSD's drivers: Intel (iwx, iwm, iwn, wpi…), Realtek (rtwn, urtwn…), Atheros (athn, ath), Ralink and MediaTek (ral, run, mwx), Broadcom (bwfm) and more, PCI and USB. Drivers written for Linux for what OpenBSD has none for: Intel Wi-Fi 7 (iwlwifi), Realtek (rtw88, rtw89), Qualcomm (ath9k, ath10k), MediaTek (mt76), older Broadcom (brcmsmac). WPA2, WPA3 and 802.1X (eduroam, companies). Only Intel AX201 has been used on a real computer by us; the others were tested on simulated cards. |
| **Ethernet** | All PCI Ethernet drivers of OpenBSD (Intel, Realtek, Broadcom, Marvell, Aquantia…), Motorcomm's YT6801, 30 USB adapters' drivers, virtio-net. |
| **Virtual machines** | KVM/QEMU guests with VirtIO devices only: virtio-blk, virtio-scsi, virtio-net, virtio-rng, virtio-gpu (2D), on the VirtIO 1.x and the legacy PCI transport ([details and limits](docs/virtual-machines.md)). |
| **Audio** | Intel HD Audio (Realtek/Conexant/… codecs, speaker/headphone jack switching, analog microphone and line-in capture), exposed through ALSA (`/dev/snd/*`). Digital microphones behind Intel's audio DSP: see **Sound**. |
| **Laptop** | Batteries and AC (`/sys/class/power_supply`), charge limit, `platform_profile`, lid switch, power and sleep buttons, ASUS WMI hotkeys, keyboard backlight (`/sys/class/leds`). |
| **Power** | Suspend-to-idle (`/sys/power/state`, Sleep in Plasma): tasks frozen, panel off, idle CPUs without a tick; wakes on a key, the touchpad, the power button or the lid. Intel HWP frequency scaling with energy/performance preferences (`/sys/devices/system/cpu/cpufreq`); Power-saver / Balanced / Performance profiles in Plasma (power-profiles-daemon API). S3 where the firmware has it. |

The reference machine is an ASUS Vivobook (Intel Tiger Lake + NVIDIA RTX 3050,
AX201 Wi-Fi, OLED panel). The full system is tested in QEMU on every change.

**Firmware settings for real machines:** turn Secure Boot off. Intel VMD and RAID/RST
mode may stay on; disks that are part of a RAID of the firmware's can only be read.

## Architecture

```mermaid
flowchart TB
    subgraph User["User space (Linux ABI)"]
        Apps["Plasma · KWin · SDDM · Firefox · Dolphin · Konsole<br/>PipeWire · bash · curl · Linux binaries (glibc)"]
        Base["FreeTNU base: bootd (PID 1) · tsh · coreutils · tpkg · tnu-update<br/>wifi · sysinstall · tnu-logind · tnu-nmd · tnu-upowerd · invidio"]
    end
    subgraph Kernel["FreeTNU kernel (Rust, no_std)"]
        Sys["Linux syscall layer (x86_64, aarch64)"]
        Core["Scheduler · VM (COW, mmap, shm) · signals · futex · epoll · IPC"]
        FS["VFS · page cache · ext3/ext4 root · FAT/ext volumes · procfs/sysfs/devfs"]
        Net["TCP/IP (BSD-style) · net80211 WLAN · Unix sockets"]
        Drv["Drivers: NVMe · AHCI · xHCI/USB · iwx · e1000/r8169 · HDA/ALSA<br/>DRM/KMS fb · ACPI AML · I2C HID · laptop platform"]
    end
    Apps --> Sys
    Base --> Sys
    Sys --> Core & FS & Net
    Core --> Drv
    FS --> Drv
    Net --> Drv
```

## The base system

| Program | What it does |
|---|---|
| `bootd`, `bootctl` | PID 1: services in `/etc/bootd/services/*.service`, restart policies, orderly shutdown |
| `tsh` | Shell: pipelines, redirections, `&&`/`\|\|`, control flow, functions, `$(...)`, globbing, history, completion |
| coreutils | One multi-call binary with more than 100 commands (`ls grep find tar ps top less mount df …`) |
| `tpkg` | APT-like package manager: dependencies, SHA-256 checks, signed indexes, automatic snapshots |
| `tnu-update` | Signed OTA system updates from GitHub releases, with rollback and history |
| `tnusnap` | System snapshots, backups and rollback |
| `man`, `apropos` | A manual page for every command, file format and concept of the system |
| `sysinstall` | Text menus and [unattended installation](docs/install.md) on NVMe, SATA, eMMC, USB and VirtIO disks |
| `wifi` | `scan`, `connect`, `status`, saved networks, autoconnect at boot |
| `invidio` | (package, preinstalled on kde-desktop) GPU report, driver choice (`drivers`, `setup`, `check`), Mesa/Vulkan install, backlight, discrete GPU power |
| `tuxjail` | Linux subsystems (Arch, Ubuntu), with `export` of their programs to the main system |
| network tools | `ifconfig`, `route`, `dhclient`, `ping`/`ping6`, `netstat`, `arp`, `host`, `nc`, `timesync` |
| `mail` | Local mail and SMTP/IMAP accounts from the shell |
| desktop services | `tnu-logind` (logind and brightness), `tnu-nmd` (NetworkManager API), `tnu-upowerd` (UPower and power-profiles-daemon APIs), `tnu-udisksd` (UDisks2 API for USB disks) |

### USB sticks

Sticks are mounted on `/media/<LABEL>` when plugged in. Unmount them before
pulling them out:

```bash
ls /media/MYSTICK
umount /media/MYSTICK                       # writes pending changes, then removes the mount
sudo mount -t vfat -o uid=1000 /dev/sdb1 /mnt   # manual mount (FAT read-write, ext2/3 read-only)
```

## Boot options

| Option | Effect |
|---|---|
| `quiet` | Quiet boot |
| `keymap=it` | Keyboard layout |
| `init=/bin/tsh` | Rescue shell |
| `noxhci` | Skip the native USB driver (safe mode) |
| `gfx=safe` | Load no GPU driver: the display stays on the firmware framebuffer with software rendering (`nomodeset` means the same) |
| `nodisk` | Skip the disk drivers (AHCI, NVMe, IDE, RAID, UFS, eMMC, VirtIO) |
| `nocd` | Leave CD and DVD drives alone |
| `mmc=hs`, `mmc=slow`, `mmc=off` | eMMC and SD: never HS200, below 26 MHz, not at all |
| `acpi.aml=0` | Do not run the ACPI AML interpreter |
| `noautomount` | Do not mount USB sticks automatically |
| `snd.debug=1` | Log every ALSA ioctl (see `dmesg -E`) |
| `xhci_budget=MS` | Boot-time budget for USB enumeration (default 2500 ms) |
| `vtd=keep` | Leave Intel VT-d as the firmware has it (it is switched off) |
| `guard=off` | Stop with a page that says why when a driver fails, instead of going on without its device |
| `careful=0` | Start the ordinary way although the last start stopped early (it would leave out the graphics driver, sound and deep power saving, or more) |
| `snd=off`, `nobsd` | No sound; none of the drivers from OpenBSD (most network cards, RAID) |
| `root=PARTUUID=…` | Mount a specific installed root filesystem |
| `mitigations=off` | No protections against speculative attacks ([docs/speculation.md](docs/speculation.md)) |

## Documentation

- [The handbook](docs/handbook/01-introduction.md): installing, desktop, laptops, servers, troubleshooting, coming from Linux
- [Laptops](docs/laptops.md): battery, power profiles, touchpad
- [Wi-Fi](docs/wifi.md): chips, firmware, `wifi` tool, troubleshooting
- [KDE Plasma and Wayland](docs/desktop-kde-wayland.md): how the desktop runs on FreeTNU
- [Editions, roles and applications](docs/editions.md): `tnu-setup`, first boot, services
- [Servers](docs/servers.md): the server edition, bootd units for nginx, Apache, MariaDB, PostgreSQL, sshd…
- [Firewall](docs/firewall.md): `tnufw`, the packet filter, flood protection
- [Kernel profiles](docs/kernel-profiles.md): `balanced`, `desktop`, `server`, `sysctl`
- [X11](docs/x11.md): Xorg on the framebuffer
- [Root filesystem](docs/rootfs.md): the on-disk ext3/ext4 root, journaling, page cache, xattrs/ACLs, crash safety
- [OTA updates and releases](docs/ota.md): bundles, signing, the release workflow
- [Speculative attacks](docs/speculation.md): Meltdown, Spectre and the like, what is done on your processor
- [Mail](docs/mail.md): local delivery, SMTP and IMAP
- [64-bit ARM](docs/arm64.md): virtual machines on a Mac, which computers, what is missing
- [Virtual machines](docs/virtual-machines.md): VirtIO devices, a QEMU/libvirt machine without emulated hardware, limits
- [Testing with QEMU](docs/testing.md): scripted VM tests (`tools/qemu_script.py`)
- [maketnu](https://github.com/tnuproject/maketnu): make a distribution of your own from FreeTNU
- [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Third-party notices](NOTICE.md)

## Building from source

Requirements (macOS/Homebrew or Linux):

- Rust stable with the `x86_64-unknown-none` target
- `qemu`, `xorriso`, `python3`, `git`, `make`, and `clang` (18 or later) for the C drivers
- `zig`, used as a cross C compiler for a few helper tools

```bash
git clone --recursive https://github.com/tnuproject/freetnu && cd freetnu
rustup target add x86_64-unknown-none
make universe       # fetch the packages the image includes (universev2)
make iso            # minimal edition -> build/FreeTNU-<version>-x86_64-minimal.iso
make iso-server     # server edition
make iso-desktop    # kde-desktop edition (Plasma, SDDM, Firefox; the root is gzip-compressed)
make isos           # all three (build/freetnu.iso links to the last one built)
make iso-arm        # 64-bit ARM (docs/arm64.md has what it needs)
make run            # QEMU, BIOS, serial console on stdio
make run-uefi       # QEMU, UEFI (OVMF)
```

Releases are built by GitHub Actions from every `vX.Y.Z` tag. Each release
contains the three ISOs for PCs, two for ARM, and signed OTA bundles (see [docs/ota.md](docs/ota.md)).

### Repository layout

```
kernel/        the kernel: arch, mm, proc, fs, net, drivers, syscall
userland/      libtnu runtime and every base-system program
rootfs/        static files of the root filesystem (/etc, services, D-Bus policies)
invidio/       GPU manager (submodule)
kernel/compat/bsd/  BSD drivers in C (submodule: tnuproject/freetnu-bsd)
boot/          limine.conf
tools/         image builders, OTA bundles, QEMU test harness
docs/          documentation and screenshots
```

## Status and known limitations

1.0 is the first version we call stable: what runs on it goes on running, and an
update can be taken back. It is not all of Linux. Of the 1,500 programs of the
Linux Test Project that pass on Linux 6.8, 96 % pass here. Side by side on the same
machines it reaches 91 to 97 % of Linux' speed (mean of 51 measurements, none above
100 %), half of it where threads and processes are started on many CPUs at once.
What is not there, or simpler than in Linux, is this:

- **One big kernel lock.** All CPUs run programs, but kernel code runs under
  one lock, so system-call-heavy workloads scale less well than on Linux.
  The contents of files are read from disks and written to them without it.
- **Speculative attacks.** On x86-64 the kernel works around the faults of
  processors known as Meltdown, Spectre (1 and 2), L1TF, MDS, TAA, Retbleed, SRSO,
  ITS, BHI and TSA, each where the processor has it; what is done on yours is in
  `/sys/devices/system/cpu/vulnerabilities` ([docs/speculation.md](docs/speculation.md)).
  These protections are new: they were tried on AMD's EPYC, on Intel's Xeon 6 and in
  emulation, not on an older processor of Intel. Nothing is done yet on 64-bit ARM,
  which says so there.
- **Suspend.** To RAM (S3) where the firmware has it, else to idle with every
  device in its lowest state (D3). Tested in virtual machines; how much a real
  laptop saves is written to `dmesg` after each sleep (`PM: awake after …`) and
  still has to be measured. No hibernation.
- **GPU acceleration is experimental.** On the one laptop that has run it, Intel's
  `i915` starts but draws with errors. AMD's drivers start on request only
  (`amdgpu=on` in `/etc/gfx.conf`): the one report there is, on an Athlon with
  Vega 3, is of a screen that stood still. `xe` and `nouveau` have not met a real card. NVIDIA's drivers load, but no real card has been seen to start,
  and they cannot share pictures with another GPU yet. **Safe graphics** in the
  boot menu does without them.
- **Disks.** The system can be on an encrypted disk (LUKS), not on LVM, and LVM is
  without mirrors, snapshots and thin volumes. Btrfs and XFS can only be read. NTFS is new: it was tested with
  volumes made by `mkntfs`, not yet with a disk that Windows has used.
- **Devices.** USB audio, the microphones and buttons of Bluetooth headsets and
  files over Bluetooth are new and have not met a real device yet, nor printing a
  real printer.
- **Wi-Fi.** Recent Realtek chips, Qualcomm's QCA6174 and QCA9377, Intel's Wi-Fi 7,
  most of MediaTek's and Broadcom's BCM4313 and 43224 have drivers that were written for
  Linux. They were tested on simulated cards; reports from real ones are welcome. Wi-Fi 7
  cards join as Wi-Fi 6 ones. Broadcom's BCM43142, 4352 and 4360 and Marvell's Wi-Fi 5
  have no driver that we may use. WPA3 needs a driver that protects management
  frames (see [docs/wifi.md](docs/wifi.md)); it was tested with a simulated radio only.
- **Not supported yet:** the microphones of AMD laptops, sound over SoundWire, the MIPI
  cameras of the newest Intel laptops, Bluetooth controllers on PCI Express (some
  laptops with Lunar Lake and later) or on a serial line, the PCI Express side of Thunderbolt docks, and
  LTE modems that are not a network adapter by themselves.
- **Containers.** Podman runs, pulls and builds containers, for the administrator
  and for ordinary users, with limits of memory, processors, processes and disk
  traffic. Docker works for the administrator; Kubernetes has not been tried.
- **64-bit ARM** has run in virtual machines only. Devices that are not on PCI have
  no driver: a Raspberry Pi has no USB and no network, a laptop with a Snapdragon
  processor no keyboard. There is no desktop for it yet.
- **Untested hardware paths.** These are tested in QEMU and only partly on the
  reference laptop: HDA codecs other than QEMU's, touchpads (those on the PS/2 port,
  of Synaptics, ALPS and Elantech, in simulation only), and other vendors'
  ACPI quirks. Please report problems with the file that `sudo tnu-report`
  writes (read it first: it names networks and addresses).

## License

FreeTNU is released under the [BSD-2-Clause license](LICENSE). Third-party
code (Limine, the OpenBSD iwx driver, firmware) keeps its own
license; see [NOTICE.md](NOTICE.md).
