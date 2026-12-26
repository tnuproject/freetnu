# Hardware

    lspci               # devices in the computer
    lsusb               # devices on USB (package usbutils)
    dmesg | less        # what the kernel found and did

    sudo tnu-report     # all of it in one file, for a report

Read the file of `tnu-report` before you give it to anybody: it names your
networks, addresses and serial numbers.

## Graphics

Every screen works at once: FreeTNU uses the picture the firmware sets up and
draws with the processor. With a driver for the graphics chip the desktop is
drawn by it, resolutions can be changed, and external screens work.

| Chip | Driver | State |
|---|---|---|
| Intel, from the first Core processors to Raptor Lake | `i915` | runs on one laptop |
| Intel Lunar Lake, Battlemage and later | `xe` | tested with a simulated chip only |
| AMD, GCN and later | `amdgpu` | not tested on a real card |
| ATI/AMD, older | `radeon` | not tested on a real card |
| NVIDIA, Turing (GTX 16, RTX 20) and later | `nvidia-open`, `nvidia` | being worked on |
| NVIDIA, any | `nouveau` | tested with a simulated card only |

The kernel chooses the driver by itself. `invidio` shows which one runs and
changes it:

    invidio                                 # the cards and their drivers
    invidio drivers                         # what there is for them
    sudo invidio setup --driver NAME        # choose one
    sudo invidio setup --driver auto        # let the system choose

NVIDIA has two drivers of its own: `nvidia-open` is built from the source NVIDIA
publishes, `nvidia` uses NVIDIA's binary core. Try the other one if a card does
not start with the first; `invidio` says why it did not.

    sudo invidio setup --driver nvidia-open
    sudo invidio setup --driver nvidia      # changes with the next restart

`nouveau` is the community's driver, for older NVIDIA cards too. The kernel uses
it once its firmware is there, and only for the chip that drives the screen:

    sudo tpkg install nouveau-firmware

**If the screen stays black**, start with the entry *safe graphics* of the boot
menu. No driver is loaded then. Repair from there:

    sudo invidio setup --driver software

Words for the kernel command line: `gfx=safe` loads no driver, `gfx=NAME`
prefers one, `drm.debug=0x1e` writes more into `dmesg`, `nvdebug` does so for
NVIDIA's driver. Every option of Intel's `i915` driver can be given as
`i915.NAME=NUMBER`. Two that save power are off, because they are known to leave
marks on the screens of some laptops: `i915.enable_psr=1` lets the panel show the
last picture by itself, `i915.enable_fbc=1` compresses the picture in memory.

## Sound

Intel HD Audio, in nearly every PC and laptop: loudspeakers, headphones,
microphones. On the desktop, choose devices with the loudspeaker in the panel.
Newer laptops have their microphones behind an audio processor that needs the
package `sof-firmware`, part of the desktop edition.

## Printers and scanners

Not supported yet.

## Webcams

USB cameras, which includes those in laptops, work in every program that uses
V4L2, such as Firefox. `ls /dev/video*` shows whether one was found.

## Wi-Fi cards

`wifi hw` names the card and its driver, or says that there is none. Intel,
Realtek (older), Atheros, Ralink, MediaTek and Broadcom have drivers, from
OpenBSD. Without one: recent Realtek chips (RTL8821CE, 8822CE, 8852) and some
of Qualcomm (QCA6174, QCA9377). A small USB adapter is the way out.

## Disks

NVMe, SATA (AHCI), eMMC, USB and VirtIO, and SD cards in readers on PCI. eMMC is
the soldered storage of small laptops and mini PCs (`/dev/mmcblk0`), up to
HS200. If it makes trouble, start with `mmc=hs` or `mmc=slow`. Not RAID modes of
the firmware.
