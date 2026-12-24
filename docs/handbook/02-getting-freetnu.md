# Getting FreeTNU

## What you need

- a PC with a 64-bit Intel or AMD processor (nearly all since 2006), with BIOS
  or UEFI;
- memory as in the table of the [introduction](01-introduction.md#three-editions).
  The live system is held in memory; an installed one needs less;
- a USB stick of 2 GB or more, or a virtual machine;
- to install: a disk of 8 GB or more (20 GB for a desktop) that may be erased.

## Download

The images are on the [website](https://tnuproject.github.io/freetnu/#download)
and on the [releases page](https://github.com/tnuproject/freetnu/releases).
Next to them is `SHA256SUMS`. Check that your download is complete:

    sha256sum -c SHA256SUMS --ignore-missing       # Linux
    shasum -a 256 -c SHA256SUMS --ignore-missing   # macOS

## Write it to a USB stick

Everything on the stick is lost. Find its name first, and look twice: these
commands overwrite the disk they are given without asking.

On Linux and FreeTNU, with the name that `lsblk` shows:

    sudo dd if=FreeTNU-VERSION-x86_64-kde-desktop.iso of=/dev/sdX bs=4M status=progress

On macOS, with the number that `diskutil list` shows:

    diskutil unmountDisk /dev/diskN
    sudo dd if=FreeTNU-VERSION-x86_64-kde-desktop.iso of=/dev/rdiskN bs=4m

On Windows, use a program such as Rufus in its "DD image" mode.

## Start from it

1. In the firmware settings of the computer, turn **Secure Boot** off and set
   the disk controller to **AHCI** (not RAID, RST or VMD).
2. Choose the stick in the boot menu of the firmware, often F12, F11, F8 or Esc.
3. The FreeTNU menu waits three seconds and starts the first entry.

The desktop appears by itself. On the other editions, log in as `liveuser`,
who has no password, or as `root` with the password `freetnu`.

You can look around: nothing on the computer's disks is changed, and what you
do is forgotten at power-off.

### If it does not start

The menu has other entries for difficult cases:

| Entry | When |
|---|---|
| safe graphics | the screen turns black or shows garbage after the start |
| safe mode | it stops while looking for USB devices, or resets |
| no Intel Wi-Fi driver | it stops when the wireless card is started |
| Wi-Fi diagnostics | to read the messages of the start, they stay on screen |
| rescue shell | nothing but a shell, for repairs |

[When something goes wrong](13-troubleshooting.md) has more.

## In a virtual machine

    qemu-system-x86_64 -M q35 -accel kvm -cpu host -smp 4 -m 8G \
        -drive file=disk.qcow2,if=virtio -nic user,model=virtio \
        -device qemu-xhci -device usb-tablet \
        -cdrom FreeTNU-VERSION-x86_64-kde-desktop.iso

Create the disk with `qemu-img create -f qcow2 disk.qcow2 30G`. In libvirt,
Proxmox and virt-manager choose VirtIO for disk and network. FreeTNU has no
drivers for the special devices of VMware, Hyper-V and Xen: choose SATA or
NVMe disks, and an Intel E1000e network card there.
