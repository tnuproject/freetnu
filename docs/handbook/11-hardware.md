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
| AMD, GCN and later | `amdgpu` | on request; one report, of a screen that stood still |
| ATI Cedar (Radeon HD 5450, 6350, 7350, R5 210) | `radeon` | starts by itself; not tested on a real card |
| ATI/AMD, older | `radeon` | on request; not tested on a real card |
| NVIDIA, Turing (GTX 16, RTX 20) and later | `nvidia-open`, `nvidia` | being worked on |
| NVIDIA, any | `nouveau` | tested with a simulated card only |

A laptop with two graphics chips draws with the one that has the screen, usually
Intel's. Beside it a NVIDIA chip from before Turing (GeForce MX150 to MX350, GTX 10)
has no work here: NVIDIA's current driver does not know it any more, so it is
switched off to save power.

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

**AMD's drivers start on request**, but for Cedar, whose simple 3D part is worth a
try (`radeon=off` in `/etc/gfx.conf` stops it). Nobody has seen them work on a real card yet,
and the one report there is (an Athlon Gold with Vega 3) is of a desktop that
stood still. Until that changes the picture of an AMD chip is the firmware's,
drawn by the processor. Whoever wants to try the driver:

    echo amdgpu=on | sudo tee -a /etc/gfx.conf      # or radeon=on
    sudo reboot

If the picture does not come or stands still, the next start goes without the
driver. `dmesg` and `/proc/interrupts` of such a try are worth a report.

Words for the kernel command line: `gfx=safe` loads no driver, `gfx=NAME`
prefers one, `drm.debug=0x1e` writes more into `dmesg`, `nvdebug` does so for
NVIDIA's driver. Every option of Intel's `i915` driver can be given as
`i915.NAME=NUMBER`. Two that save power are off, because they are known to leave
marks on the screens of some laptops: `i915.enable_psr=1` lets the panel show the
last picture by itself, `i915.enable_fbc=1` compresses the picture in memory.

## Sound

Intel HD Audio, in nearly every PC and laptop: loudspeakers, headphones,
microphones. On the desktop, choose devices with the loudspeaker in the panel.

| Sound | How far it is |
|---|---|
| The board's own sound: HD Audio of Intel, AMD, NVIDIA, VIA… with any codec | loudspeakers, headphones, line in and out, microphones; front and back jacks of a desktop computer |
| Boards from before 2005: AC'97 of Intel, AMD, nForce | tested in virtual machines |
| Displays at HDMI and DisplayPort | with the graphics drivers for Intel, AMD and NVIDIA; tested with simulated cards |
| USB headsets and converters | tested with a simulated device |
| Microphones of Intel laptops, 8th to 14th generation Core | with the package `sof-firmware`, part of the desktop edition; tested with a simulated one |
| Those of the Core Ultra 100 and 200 (Meteor Lake, Arrow Lake) | the same; not yet of the 200V and 300 (Lunar Lake, Panther Lake) |
| Microphones of AMD laptops, Ryzen 4000 and later | nothing to install; tested with a simulated one |

A **display with loudspeakers** is a sound card of its own, with the name of the
display. It comes when the display is plugged in and goes with it. The picture has to
come from the graphics card's driver: with the *safe graphics* of the boot menu there
is no sound at HDMI.

The jacks of a **desktop computer** are watched: headphones silence the loudspeakers,
and a recording takes the microphone that is plugged in, then the line input, then
the microphone of the case.

To hear what works, without a desktop:

    cat /proc/asound/cards          # the sound cards and their numbers
    sndtest 2 440                   # two seconds of a tone at card 0
    sndtest 2 440 1                 # at card 1
    sndtest -r 3                    # listen for three seconds: how loud was it?
    cat /proc/driver/sound          # all there is to know, for a report

Words for the kernel command line: `snd.display=off` (no sound at displays),
`snd.dmic=0` (never use the microphones of the lid) and `snd.dmic=2` (use them
although nothing says that they are there).

S/PDIF, SoundWire and the AC'97 chips of VIA, SiS and ATI have no driver yet.

## Temperatures

The processor (Intel, and AMD from the Phenom on), NVMe disks and what the firmware
measures are in `/sys/class/hwmon` and `/sys/class/thermal`, where the programs of
other systems look for them. `sensors=off` on the kernel command line leaves them alone.

## Printers and scanners

    sudo tpkg install printing

From then on they set themselves up:

- **On USB**, a printer has its queue a few seconds after it is plugged in, and
  its scanner is there too. Printers of the last ten years or so need no driver
  (IPP over USB). For older ones the best driver among those installed is
  chosen: PostScript, PCL, Brother, Samsung and Epson.
- **On the network**, a printer that knows AirPrint or IPP Everywhere shows up in
  the print dialog of every program.

What there is, and by hand:

    lpstat -e                       # printers found
    lp -d NAME file.pdf             # print
    scanimage -L                    # scanners found
    scanimage --format=png > page.png

`http://localhost:631` manages queues and jobs in the browser (user `root`, or
one of the group `wheel`). On the desktop install `print-manager` for the page in
System Settings, and `skanlite` or `simple-scan` to scan. Printers whose maker
only has a closed driver for Linux with glibc do not work.

## Webcams

USB cameras, which includes those in laptops, work in every program that uses
V4L2, such as Firefox. `ls /dev/video*` shows whether one was found.

## Wi-Fi cards

`wifi hw` names the card and its driver, or says that there is none. Intel,
Realtek, Atheros, Ralink and MediaTek have drivers, from OpenBSD and Linux, and
some of Broadcom's. Without one: Broadcom BCM4313, 43142, 43224, 4352 and 4360,
Realtek RTL8723BE, 8812AE and 8821AE. A small USB adapter is the way out; those
that show a CD with their Windows driver first are switched over by themselves.

## Internet through a phone

Plug the phone in with a cable that carries data, and switch its sharing on:

- **Android**: *Settings, Network, Hotspot and tethering, USB tethering*.
- **iPhone**: *Settings, Personal Hotspot*. Unlock it and answer *Trust* when it
  asks. That question needs the package `usbmuxd`, which the desktop editions have.

The connection is there a few seconds later (`ip addr` shows it, `ue0`,
`urndis0`, `cdce0` or `ipheth0`). `cat /proc/driver/net` says what is plugged in and
why a network does not work.

## Touchpads

Two fingers scroll and three make gestures on touchpads that are connected by I2C
(most laptops since about 2015) and on those of Synaptics, ALPS and Elantech on the
PS/2 port (before that). What the system does not know is a mouse.
`cat /proc/driver/touchpad` names the pad. `nopad` on the kernel's command line
makes a PS/2 touchpad a mouse again.

## Disks

NVMe, SATA, IDE, UFS, eMMC, USB and VirtIO, and SD cards in readers on PCI. eMMC
is the soldered storage of small laptops and mini PCs (`/dev/mmcblk0`), up to
HS200. If it makes trouble, start with `mmc=hs` or `mmc=slow`.

Intel's "RST", "RAID" and "VMD" settings in the firmware may stay on. A disk that
is part of a RAID made there can only be read.

RAID, SAS and SCSI adapters of servers have drivers from OpenBSD: LSI/Broadcom
MegaRAID and Fusion-MPT, HP Smart Array, Areca, 3ware, Adaptec, and VMware's
paravirtual adapter. Few have been tried, and those only in a virtual machine:
do not trust them with the only copy of something.

## CDs, DVDs and Blu-ray discs

Drives on SATA, IDE and USB are `/dev/sr0`. A disc is mounted when it is put in,
with ISO 9660 or UDF; `eject` opens the drawer. Discs cannot be written.
`nocd` on the kernel's command line leaves the drives alone.

## Controllers, touch screens and pens

Xbox 360 and Xbox One controllers, by cable or with the wireless receiver, and
those that are ordinary HID devices work in games as on Linux
(`/dev/input/event*`). Touch screens and pens of laptops work in programs that
use libinput. They do not vibrate yet. All this was tried with simulated devices.

## Serial adapters

USB adapters with chips from FTDI, Prolific, Silicon Labs (CP210x) and WCH
(CH340), and boards such as an Arduino appear as `/dev/ttyUSB0` or
`/dev/ttyACM0`. Whoever sits at the computer may use them:

    stty -F /dev/ttyUSB0 115200 raw -echo
    cat /dev/ttyUSB0
