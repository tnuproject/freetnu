<div align="center">

# FreeTNU

**A Unix-like operating system for x86_64, written from scratch in Rust.**

Its own kernel speaks the Linux system call ABI, so unmodified Linux programs
run on it, from `bash` and `curl` to KDE Plasma 6 and Firefox.

[![build-and-release](https://github.com/tnuproject/freetnu/actions/workflows/release.yml/badge.svg)](https://github.com/tnuproject/freetnu/actions/workflows/release.yml)
[![Latest release](https://img.shields.io/github/v/release/tnuproject/freetnu?sort=semver)](https://github.com/tnuproject/freetnu/releases)
[![License: BSD-2-Clause](https://img.shields.io/badge/license-BSD--2--Clause-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/kernel-Rust%20no__std-orange)
![Arch](https://img.shields.io/badge/arch-x86__64-lightgrey)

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

   They are hybrid BIOS/UEFI images.
2. **Write it to a USB stick.** On macOS use `/dev/rdiskN` (find it with
   `diskutil list`). Turn Secure Boot off in the firmware.
   ```bash
   sudo dd if=FreeTNU-<version>-x86_64-<edition>.iso of=/dev/sdX bs=4M status=progress && sync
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
| **CPU** | x86_64 with SSE2. AVX/AVX-512 state is saved with XSAVE. SMP: every CPU runs user programs (the kernel itself is serialized by one lock). |
| **Firmware** | BIOS and UEFI (Limine). ACPI: poweroff, reboot, AML namespace, EC queries. |
| **Graphics** | Native resolution through the firmware framebuffer, drawn by the CPU (Mesa llvmpipe/lavapipe). The kde-desktop edition also has the Intel (i915), Radeon and AMDGPU kernel drivers, from OpenBSD's port of Linux's: they are **new and not tested on real hardware yet**. If one hangs, or nobody logs in after its first start, the next boot leaves it off; *Safe graphics* in the boot menu does too. For NVIDIA GPUs from Turing (GTX 16, RTX 20) on there are NVIDIA's open kernel modules, installed by invidio together with NVIDIA's libraries: they load and look for the card in a simulation, and have **never run on a real one**; drawing on the laptop's panel through them (PRIME) is not there yet. See [invidio](https://github.com/tnuproject/invidio). |
| **Backlight** | Intel PCH PWM (LCD) and eDP AUX DPCD (OLED). ACPI `_BCM` and brightness hotkeys. |
| **Storage** | NVMe, AHCI (SATA SSD/HDD), eMMC (up to HS200) and SD card readers on PCI, USB mass storage (bulk-only SCSI), virtio-blk and virtio-scsi disks. GPT and MBR partitions. |
| **Filesystems** | ext3/ext4 root (JBD2 journal, extents, htree directories, page cache for large files, xattrs and POSIX ACLs). FAT12/16/32 and exFAT volumes read-write with long names; ext2/ext3/ext4 and NTFS volumes (USB disks, other partitions) read-write. Swap on partitions and files. |
| **USB** | xHCI (USB 2/3, MSI-X), hubs at any depth, HID boot keyboards and mice, mass storage, hot-plug. Every other device is reachable from user space through usbfs (`/dev/bus/usb`, libusb): fingerprint readers (libfprint/fprintd), `lsusb`, pyusb… |
| **USB audio** | Headsets, microphones, speakers and converters (USB audio class 1 and 2), each as a sound card of its own, with their volume buttons. Tested with a simulated device, not with real ones yet. |
| **Bluetooth** | Keyboards, mice and headphones (classic and Low Energy, secure pairing, A2DP sound through PipeWire), from KDE or with `bluetooth`. A stack of our own in Rust, `tnu-btd`. Tested with simulated devices, not with real ones yet. |
| **Sound** | Intel HD Audio codecs: speakers, headphones, line and microphone jacks. The microphones in the lid of Intel laptops (Cannon Lake to Raptor Lake), which are behind the audio DSP: the kernel loads the Sound Open Firmware (package `sof-firmware`, in kde-desktop) and takes their sound. The DSP part is tested against a simulated one, not on a real laptop yet. |
| **Webcams** | USB cameras (UVC 1.0 to 1.5: YUYV, NV12, MJPEG, H.264, infrared) as `/dev/video*` with the V4L2 interface. Tested with a simulated camera and Firefox, not with a real one yet. |
| **Input** | PS/2 keyboard and mouse, USB HID, I2C HID touchpads (Windows Precision → Linux multitouch). All FreeBSD console keymaps (`keymap=`, chosen in the installer). |
| **Wi-Fi** | OpenBSD's drivers: Intel (iwx, iwm, iwn, wpi…), Realtek (rtwn, urtwn…), Atheros (athn, ath), Ralink and MediaTek (ral, run, mwx), Broadcom (bwfm) and more, PCI and USB. WPA2-PSK. Only Intel AX201 has been used on a real computer so far. Not covered: recent Realtek chips (rtw88/rtw89), ath10k and later. |
| **Ethernet** | All PCI Ethernet drivers of OpenBSD (Intel, Realtek, Broadcom, Marvell, Aquantia…), 30 USB adapters' drivers, virtio-net. |
| **Virtual machines** | KVM/QEMU guests with VirtIO devices only: virtio-blk, virtio-scsi, virtio-net, virtio-rng, on the VirtIO 1.x and the legacy PCI transport ([details and limits](docs/virtual-machines.md)). |
| **Audio** | Intel HD Audio (Realtek/Conexant/… codecs, speaker/headphone jack switching, analog microphone and line-in capture), exposed through ALSA (`/dev/snd/*`). DSP-attached digital microphones (SOF) are not supported. |
| **Laptop** | Batteries and AC (`/sys/class/power_supply`), charge limit, `platform_profile`, lid switch, power and sleep buttons, ASUS WMI hotkeys, keyboard backlight (`/sys/class/leds`). |
| **Power** | Suspend-to-idle (`/sys/power/state`, Sleep in Plasma): tasks frozen, panel off, idle CPUs without a tick; wakes on a key, the touchpad, the power button or the lid. Intel HWP frequency scaling with energy/performance preferences (`/sys/devices/system/cpu/cpufreq`); Power-saver / Balanced / Performance profiles in Plasma (power-profiles-daemon API). No S3. |

The reference machine is an ASUS Vivobook (Intel Tiger Lake + NVIDIA RTX 3050,
AX201 Wi-Fi, OLED panel). The full system is tested in QEMU on every change.

**Firmware settings for real machines:** set SATA mode to AHCI (not RAID/RST),
turn Intel VMD off (otherwise the disks are hidden), and turn Secure Boot off.

## Architecture

```mermaid
flowchart TB
    subgraph User["User space (Linux ABI)"]
        Apps["Plasma · KWin · SDDM · Firefox · Dolphin · Konsole<br/>PipeWire · bash · curl · Linux binaries (glibc/musl)"]
        Base["FreeTNU base: bootd (PID 1) · tsh · coreutils · tpkg · tnu-update<br/>wifi · sysinstall · tnu-logind · tnu-nmd · tnu-upowerd · invidio"]
    end
    subgraph Kernel["FreeTNU kernel (Rust, no_std)"]
        Sys["Linux x86_64 syscall layer"]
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
| `tuxjail` | Linux subsystems (Alpine, Ubuntu), with `export` of their programs to the main system |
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
| `nodisk` | Skip the disk drivers (AHCI, NVMe, eMMC, VirtIO) |
| `mmc=hs`, `mmc=slow`, `mmc=off` | eMMC and SD: never HS200, below 26 MHz, not at all |
| `acpi.aml=0` | Do not run the ACPI AML interpreter |
| `noautomount` | Do not mount USB sticks automatically |
| `snd.debug=1` | Log every ALSA ioctl (see `dmesg -E`) |
| `xhci_budget=MS` | Boot-time budget for USB enumeration (default 2500 ms) |
| `root=PARTUUID=…` | Mount a specific installed root filesystem |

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
- [Mail](docs/mail.md): local delivery, SMTP and IMAP
- [Virtual machines](docs/virtual-machines.md): VirtIO devices, a QEMU/libvirt machine without emulated hardware, limits
- [Testing with QEMU](docs/testing.md): scripted VM tests (`tools/qemu_script.py`)
- [maketnu](https://github.com/tnuproject/maketnu): make a distribution of your own from FreeTNU
- [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md) · [Third-party notices](NOTICE.md)

## Building from source

Requirements (macOS/Homebrew or Linux):

- Rust stable with the `x86_64-unknown-none` target
- `qemu`, `xorriso`, `python3`, `git`, `make`
- `zig`, used as a cross C compiler for a few helper tools

```bash
git clone --recursive https://github.com/tnuproject/freetnu && cd freetnu
rustup target add x86_64-unknown-none
make universe       # fetch the packages the image includes (universev2)
make iso            # minimal edition -> build/FreeTNU-<version>-x86_64-minimal.iso
make iso-server     # server edition
make iso-desktop    # kde-desktop edition (Plasma, SDDM, Firefox; the root is gzip-compressed)
make isos           # all three (build/freetnu.iso links to the last one built)
make run            # QEMU, BIOS, serial console on stdio
make run-uefi       # QEMU, UEFI (OVMF)
```

Releases are built by GitHub Actions from every `vX.Y.Z` tag. Each release
contains the three ISOs and a signed OTA bundle (see [docs/ota.md](docs/ota.md)).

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

FreeTNU is a young system. Its desktop runs real KDE software, but some parts
are still simpler than Linux's:

- **One big kernel lock.** All CPUs run programs, but kernel code runs under
  one lock, so system-call-heavy workloads scale less well than on Linux.
  Writing to a disk of any kind (NVMe, SATA, eMMC, USB, virtio-blk) does not hold
  the lock; reading still does in part, and so do virtio-scsi disks.
- **Suspend.** To RAM (S3) where the firmware has it, else to idle with every
  device in its lowest state (D3). Tested in virtual machines; how much a real
  laptop saves is written to `dmesg` after each sleep (`PM: awake after …`) and
  still has to be measured. No hibernation.
- **GPU acceleration is experimental.** On the one laptop that has run it, Intel's
  `i915` starts but draws with errors. AMD's drivers, `xe` and `nouveau` have not
  met a real card. NVIDIA's drivers load, but no real card has been seen to start,
  and they cannot share pictures with another GPU yet. **Safe graphics** in the
  boot menu does without them.
- **Disks.** LUKS and LVM work for data disks, not yet for the system itself, and
  LVM without mirrors, snapshots and thin volumes. No Btrfs or XFS. NTFS is new: it was tested with
  volumes made by `mkntfs`, not yet with a disk that Windows has used.
- **Devices.** No headset microphones or file transfer over Bluetooth. USB audio
  is new and has not met a real headset yet.
- **Wi-Fi.** The newest Realtek and Qualcomm chips have no driver. WPA3 works with
  Intel's cards from Wi-Fi 5 on and Qualcomm's Wi-Fi 6 and 7, not with the others;
  it was tested with a simulated radio only.
- **Containers.** Podman runs, pulls and builds containers, for the administrator
  and for ordinary users. Limits of processor time and memory work for the
  administrator's only, there is no limit for disk traffic, and file data in memory
  is not counted. Docker has not been tried. No VLANs or VXLAN between machines.
- **Untested hardware paths.** These are tested in QEMU and only partly on the
  reference laptop: HDA codecs other than QEMU's, touchpads, and other vendors'
  ACPI quirks. Please report problems with the file that `sudo tnu-report`
  writes (read it first: it names networks and addresses).

## License

FreeTNU is released under the [BSD-2-Clause license](LICENSE). Third-party
code (Limine, the OpenBSD iwx driver, firmware) keeps its own
license; see [NOTICE.md](NOTICE.md).
