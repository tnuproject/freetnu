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
- [x] tpkg (apps → /apps, legacy → /usr, /bin), local repository
- [x] tnu-update OTA bundles with snapshot and rollback
- [x] tnusnap snapshot/backup/rollback (copy-based on the in-memory FS)
- [x] sysinstall TUI (preview install)

## Done (0.2 development)

- [x] BSD-style TCP/IP stack (IPv4/IPv6, TCP, UDP, ICMP, ARP, SLAAC, DHCP, DNS)
- [x] NIC drivers: virtio-net, e1000/e1000e, RTL8139, RTL8111/8168/8169
- [x] WLAN layer (net80211-style, WPA2-PSK/CCMP) — no chip driver yet
- [x] tpkg over HTTPS with Ed25519-signed indexes; universev2 repository
- [x] tuxjail Linux subsystems (Arch, Ubuntu), Linux ABI for glibc and musl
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
      NVIDIA Optimus power-down, Mesa/Vulkan installation, driver registry
      with setup and a software rendering fallback
- [x] ACPI AML interpreter, batteries, AC, lid, buttons, ASUS WMI hotkeys,
      keyboard backlight; I2C HID precision touchpads
- [x] Intel HD Audio with an ALSA interface (PCM, controls, timers), SysV IPC,
      PipeWire and plasma-pa
- [x] USB hubs, USB mass storage, FAT12/16/32 read-write and ext2/3 read-only
      volumes, automount of USB sticks on /media
- [x] AVX/AVX-512 for programs (XSAVE context switching)

## Done (0.4.0)

- [x] Editions: `minimal`, `server` (OpenSSH, nginx and more preinstalled)
      and `kde-desktop`, named `FreeTNU-<version>-x86_64-<edition>.iso`
- [x] Server packages in universev2: nginx, Apache, MariaDB, PostgreSQL,
      Redis, OpenSSH, ... with bootd units (disabled until enabled)
- [x] Installed systems no longer mention the live system or sysinstall
- [x] SMP: per-CPU run queues with work stealing, tickless idle on the
      application processors, TSC-deadline timers where the CPU has them
- [x] ext4 extents, xattrs and POSIX ACLs; page cache for large files
- [x] Hardening: KASLR (PIE kernel relocated by Limine), SMAP, SMEP, UMIP,
      stack canaries, W^X audit of the kernel mappings
- [x] gzip-compressed initramfs (unpacked by the kernel)
- [x] SDDM password login (PAM setcred), DRM display ownership fixes
- [x] `dd`, `lsblk`, regex `grep`, `pgrep`/`pkill`

## Done (0.4.1)

- [x] exFAT volumes read-write (USB sticks, SD cards, external disks)
- [x] Suspend-to-idle (`/sys/power/state`, logind `Suspend`)
- [x] Intel HWP frequency scaling with EPP profiles (intel_pstate interface);
  since 0.7.0 also Intel processors before Skylake (SpeedStep) and AMD (CPPC,
  P-states)

## Done (0.4.2)

- [x] ext4 htree (dir_index) directories: hashed index written for every
  directory larger than one block, read by Linux and e2fsck
- [x] Power profiles in Plasma (the power-profiles-daemon D-Bus API in
  tnu-upowerd: Power-saver, Balanced, Performance; holds)
- [x] The installed system no longer carries the live session's logs and
  SDDM state
- [x] Priority-inheritance futexes (FUTEX_LOCK_PI/UNLOCK_PI/TRYLOCK_PI):
  PulseAudio clients such as kded6 no longer abort

## Done (0.4.3)

- [x] UDisks2 API (tnu-udisksd): USB disks in Plasma's Disks & Devices,
  Dolphin and `udisksctl` (mount, unmount, eject, power off)

## Done (0.5.0)

- [x] 32-bit (i386) Linux programs: ELF32 loader (static, PIE and with a
  dynamic loader, all below 4 GiB), `int 0x80` system calls translated to
  the native ones (stat64, iovec, msghdr and control messages, sigaction,
  siginfo, timespec/timeval, flock, rlimit, rusage, sysinfo, select,
  socketcall, SysV shm, ...), the 64-bit time calls, i386 signal frames,
  set_thread_area TLS descriptors, MAP_32BIT
- [x] GDT laid out as Linux's (user selectors 0x23/0x2b/0x33)

## Done (0.5.1, kernel)

- [x] `modify_ldt` (32-bit Wine), `arch_prctl(ARCH_SET_GS)`, segment
  registers and TLS descriptors kept per task for 64-bit programs too,
  signals and system calls from 32-bit code of a 64-bit program, `int 0x80`
  from any code segment. 16-bit segments are refused with EINVAL (as Linux
  without CONFIG_X86_16BIT), so Win16 programs cannot run
- [x] No user-controlled segment, base, flag or signal frame faults in ring 0:
  IRETQ and selector loads have fixups (SIGSEGV, or a null selector), NMI,
  debug, machine check and double fault have their own stacks and entry;
  signal frames are only written where the program itself may write
  (`tests/progs/segstress.c`, `tests/qemu/segments.txt`)
- [x] Mount and user namespaces (unshare, clone, pivot_root), chroot,
  capabilities, set-id programs and `no_new_privs`: paths are walked place by
  place, so no symlink, `..`, descriptor or mount leads out of a sandbox;
  read-only mounts are read-only for every call. bubblewrap works as root and
  as an ordinary user (`tests/progs/ns_escape.c`, `tests/qemu/namespaces.txt`).
- [x] Network namespaces: a stack of its own with a loopback and nothing else
  (`bwrap --unshare-all`); no virtual interfaces to connect them yet
- [x] Process, host name, IPC and cgroup namespaces (clone, unshare, setns,
  `/proc/PID/ns`): numbers are translated in every call, in signals, sockets,
  locks and /proc; process 1 adopts orphans and takes the others with it
  (`kernel/src/proc/ns.rs`, `tests/progs/pidns.py`)
- [x] Overlay file systems, with the whiteouts and opaque directories of Linux
  (`kernel/src/fs/overlay.rs`, `tests/progs/overlay.py`)
- [x] Address space layout randomisation for 64-bit programs
- [x] Long chains no longer overflow the kernel stack or stop the machine:
  tasks that end each other, deep directory trees, bind mounts of a directory
  in itself, sockets sent through sockets, nested epoll sets
  (`tests/progs/regress.c`, `tests/qemu/regress.txt`, `tests/qemu/disk-*.txt`)
- [x] `umount` writes a disk back although another mount namespace still has
  it, and the disk can be mounted again meanwhile (`tests/qemu/volume-*.txt`)
- [x] epoll: edge-triggered and one-shot items, nesting, mount-table events
  (`tests/progs/epoll.c`); ppoll, pselect6 and epoll_pwait use their signal
  mask; MSG_CTRUNC
- [x] Interactive SSH logins: descriptors sent over a stream socket stay with
  their bytes, no made-up IP options (`tests/qemu/server-session.txt`)
- [x] ptrace (breakpoints, single steps, system calls, followed children and
  threads), signals with siginfo, job control, POSIX timers, seccomp filters,
  file locks, message queues, pidfds; directory, root and umask shared by the
  threads of a process (`tests/progs/posix.c`, `tests/qemu/posix.txt`)
- [x] Graphics drivers i915, radeon and amdgpu (OpenBSD's port of Linux's DRM)
  as kernel images, with their firmware and Mesa's Vulkan and video drivers in
  the desktop edition. They compile and link; not yet run on real hardware

## Done (0.6.0, virtual machines)

- [x] VirtIO core: the VirtIO 1.x PCI transport (capabilities, 64-bit
  features, FEATURES_OK) and the legacy I/O port transport behind one
  interface; split virtqueues with indirect descriptors; everything the host
  returns is checked before use
- [x] virtio-blk (`/dev/vdX`, major 254): 512-byte to 4Kn blocks, read-only
  disks, flush, serial numbers, request limits, reset and recovery after a
  request the host never completes
- [x] virtio-scsi: target and LUN scan, disks as `/dev/sdX` (READ/WRITE 10
  and 16, sense data, write protection, serial numbers): the disk interface
  of Google Cloud and many OpenStack clouds
- [x] virtio-net rewritten on the core: modern and legacy devices, link
  state, host MTU, mergeable receive buffers
- [x] virtio-rng feeds the kernel's random generator at boot and every 10 s
- [x] `sysinstall` installs to virtio-blk and virtio-scsi disks; they boot
  under SeaBIOS and OVMF (`docs/virtual-machines.md`,
  `tests/qemu/virtio_test.py`)
- [x] Read-only disks: `BLKROGET`, `EPERM` on write, `mount` falls back to
  read-only; `dd` reports read errors

## Done (0.6.0, more devices of Linux's, two computers that did not start)

- [x] The firmware's memory map is mapped before it is read: a page fault at the
  start on an HP Spectre 13 (`tests/qemu/efimap/run.py` has such a firmware)
- [x] A computer that stops while it starts does not do so for ever
  (`laststop.rs`): the next start leaves out what is most likely at fault
- [x] Disks: Intel VMD, Intel's RAID mode, IDE, UFS, RAID/SAS/SCSI adapters
- [x] CD, DVD and Blu-ray drives, ISO 9660, UDF, `eject`
- [x] Realtek's card readers (rtsx)
- [x] USB controllers from before xHCI: EHCI, OHCI, UHCI
- [x] Game controllers, touch screens, pens, `/dev/uinput`
- [x] USB serial adapters and modems, `stty` for them
- [x] 64-bit ARM: a kernel stack that runs out is told on a stack kept for that

- [x] Wireless drivers written for Linux run unchanged, as images (`linuxwlan`):
  rtw88, rtw89, ath9k, ath10k, mt76, since 0.7.0 iwlwifi (Wi-Fi 7) and brcmsmac
  (permissive licences only; `docs/wifi.md`)
- [x] Interrupts that get lost are noticed, and the device is polled
- [x] Phones that share their network: RNDIS, CDC, NCM, iPhone; adapters that
  begin as a CD; mice that are keyboards too
- [x] PS/2 touchpads with fingers: Synaptics, Elantech, ALPS (`ps2pad.rs`)

Next: reports from real cards and pads for all of the above, then
AMD's microphones, SoundWire, drivers of Hyper-V.

## Done (0.5.23, a failing driver no longer stops the computer)

- [x] Work of drivers is guarded (`guard.rs`): a panic or a fault while a device
  is started, in an interrupt, a kernel thread, a timer or the firmware's ACPI
  code leaves out that device; one in a system call ends the program
- [x] `/proc/driver/failed` says what was left out and where it failed
- [x] The stop page names the reason, readable on a photograph
- [x] `tests/qemu/guard/run.sh`: every part of the start fails once, on purpose

Next: what failed on the ThinkPad (11th generation Core, started from a USB
stick) that this was written for: `/proc/driver/failed`, or a photograph of the page.

## Done (0.5.22, PCs without keyboard, mouse and network)

- [x] Intel VT-d is switched off when the firmware leaves it on (`vtd.rs`,
  `tests/qemu/vtd/run.sh`: DMA locked, interrupts locked, no address)
- [x] PCI bridges pass on what their devices write; addresses for devices
  behind any host bridge, not only bus 0
- [x] Realtek RTL8168M, and revisions without a name yet

Next: somebody with an ASRock H810M-H (or another Core Ultra 200 board) tells
whether keyboard, mouse and network work.

## Done (0.5.21, PCs with AMD graphics)

- [x] `amdgpu` and `radeon` start on request (`/etc/gfx.conf`): one report of a
  desktop that stood still, on an Athlon Gold with Vega 3
- [x] Interrupts of these cards that stay away: their driver is called at every
  tick (tested with a network card: `irq.lose=em`)
- [x] A driver whose pictures do not appear stays off (`/var/lib/gfx/bad`)
- [x] `tnu-update` takes bundles from a mirror

Next: somebody with an AMD card tries `amdgpu=on` and sends `dmesg`.

## Done (0.5.20, 64-bit ARM)

- [x] The kernel, the base system, installer, packages and updates for
  `aarch64`: virtual machines and computers with UEFI and ACPI
  ([docs/arm64.md](docs/arm64.md)); editions `minimal` and `server`
- [x] The OpenBSD drivers for network, Wi-Fi and USB adapters on it
- [x] virtio-gpu in 2D

Next for ARM: devices of the platform (USB, SD card and network of a Raspberry
Pi, with memory the processor's caches do not cover), keyboards and touchpads on
I2C of Snapdragon laptops, device trees, a desktop; phones after that.

## Done (0.8.0, the base of CachyOS; measured beside Linux)

- [x] glibc and the packages of CachyOS and Arch Linux instead of musl and
  Alpine's; installed systems change over by themselves, databases included
- [x] `tests/parity`: the Linux Test Project and a table of speeds under both
  kernels, on the same machine; 95 % of the tests that pass on Linux pass
- [x] Calls without the kernel lock (`kernel/src/swift`): files by name, reads,
  pipes, sockets, futexes, epoll, page faults
- [x] Landlock, keys, time namespaces, inotify and fanotify, leases, loop
  devices, holes in files, POSIX message queues as files, AIO

## Done (1.0.0, the first stable version)

- [x] Protections against the faults of processors, on x86-64: page tables of its
  own for the kernel (Meltdown) with PCID, retpolines and safe returns (Spectre 2,
  Retbleed, SRSO, ITS), buffers emptied on the way out (MDS, TAA, TSA), the
  history of branches (BHI), addresses of programs masked (Spectre 1); told in
  `/sys/devices/system/cpu/vulnerabilities` ([docs/speculation.md](docs/speculation.md))
- [x] Speed beside Linux, both with their protections and both without
- [x] Squashfs, read only; `/dev/rtc`
- [x] An end of a pipe waits awake for the other one

## Done (1.0.1)

- [x] Each program that opens a keyboard, mouse or touchpad has its own queue of
  events, and can keep the device to itself (`EVIOCGRAB`)
- [x] Wireless cards take another address; their own stays known; `udev` names
  them as with Linux
- [x] What an access point acknowledges shows that it is there: a quiet network is
  not left any more
- [x] `termios2`, `TIOCGPTPEER`; `adjtimex` sets the clock

## After 1.0

The goal of 1.0: a kernel comparable to FreeBSD, a real alternative to
Linux, that runs Steam games through ProtonTNU (a fork of Proton-GE).

- The protections on 64-bit ARM, and on real processors of Intel.
- Next: runtime PM for idle PCI devices; ext4 64bit/metadata_csum write
  support; virtual network interfaces.
- **0.5.2**: Steam client; **ProtonTNU** (a fork of Proton-GE).
- **0.5.x**: block I/O that sleeps instead of spinning, MSI for NVMe, AHCI
  and audio; finer kernel locking (the big kernel lock split up);
  Vulkan/OpenGL acceleration for Intel Xe (DRM driver, Mesa iris and ANV).
- Later: S3 suspend; NVIDIA; more Wi-Fi chips (iwm, rtwn, athn, run);
  Bluetooth (HCI over USB); USB audio and UVC webcams; TNUFS, a
  copy-on-write filesystem with checksums and O(1) snapshots.
