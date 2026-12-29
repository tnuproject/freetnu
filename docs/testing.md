# Testing FreeTNU

## Scripted QEMU runs

`tools/qemu_script.py` boots an ISO in QEMU (q35, 2 GB) and drives the serial
console:

```
WAIT login:
SEND root\n
WAIT assword:
SEND freetnu\n
WAIT #
SEND wifi scan\n
SLEEP 5
MON screendump /tmp/screen.ppm
```

```
python3 tools/qemu_script.py build/freetnu.iso test.txt --out log.txt \
        --qemu-args "-drive file=disk.img,if=none,id=d0 -device nvme,drive=d0,serial=1"
```

`MON` sends QEMU monitor commands: `sendkey`, `mouse_move`, `screendump`...
To pick another boot menu entry, send `MON sendkey down` (and `ret`) in the
first two seconds.

`QEMU=/path/to/qemu-system-x86_64` makes `qemu_script.py` and `vm.py` use another
build of QEMU. Without hardware virtualization, QEMU 11.1.4 has a bug that looks
like a kernel bug: an 80-bit x87 store across the end of a page writes into
whatever page follows in physical memory. Wine and Chromium do that, and the
machine then reports `free page ... was changed`. `tests/qemu/x87cross.txt` tells
whether a QEMU has it; the cause is the unsigned subtraction in `access_ptr()`
in `target/i386/tcg/access.c`.

Another one: `vpmaskmovd` and its like (AVX, AVX2) read the whole vector, also the
parts that the mask leaves out, which a real processor does not touch. At the edge
of a mapping that is a page fault that no computer would have: Qt draws scaled
pictures so, and KWin or KRunner then end now and then with a fault in
`libQt6Gui.so.6`. Start desktops with `-cpu max,-avx2`.

`tests/qemu/devices` has devices that QEMU does not: `dev-testcam.c` is a USB
camera whose picture `tests/progs/camera.c` can check pixel by pixel. Copy the
file to `hw/usb/` of QEMU's sources, add it beside `dev-wacom.c` in
`hw/usb/meson.build`, and build with `--target-list=x86_64-softmmu`. Then set
`QEMU` as above and run `tests/qemu/camera.txt`.

Bluetooth has a simulated controller, `tests/qemu/devices/dev-testbt.c`, built
into QEMU the same way. The radio behind it and the devices around it (a mouse,
a keyboard that wants a code, headphones, a phone) are `tests/qemu/btsim.py`;
`python3 tests/qemu/bluetooth.py build/freetnu.iso` pairs with all of them and
checks how the chips of Intel, Realtek, MediaTek, Qualcomm, Atheros and Broadcom
are given their firmware; the side of the chip is `tests/qemu/btchips.py`.

`... bluetooth.py build/freetnu.iso voice voice1` does it with a headset that
has a microphone: PipeWire (from the network) plays a tone into it while it
records what the headset says, at 8 and 16 kHz, and the suite checks that both
arrive clean. `voice1` does it on a controller without the setting for 16 kHz
(`alts=6`), as many are. Both press the buttons of the headset too.

`... bluetooth.py build/freetnu.iso files` sends files to a simulated phone and
takes files from it with the command, also when the phone goes away, the disk is
full or a name means harm. `obex` does it over D-Bus, as a desktop does; its
packages come from the network.

`tests/volumes/large.sh` writes, reads and copies a file larger than memory, with
several readers at once: give the machine 512 MB to 2 GB and an NVMe disk.
`tests/volumes/full.sh` fills a small disk of every type and checks that programs
are told, and that what was taken is there after an unmount.

Printers and scanners are `tests/qemu/printing.py build/freetnu.iso`: one on the
network that is found by its name, one that speaks IPP over USB, and an old
laser printer (`tests/qemu/devices/dev-testprn.c`, built into QEMU as above).
Behind them is `ippeveprinter`, which macOS and CUPS have. Packages come from the
network, or with `PRINT_REPO=http://10.0.2.2:4758` from
`tests/qemu/repo_server.py 4758 universev2/out`.

Sound is `QEMU=... tests/qemu/sound.py build/freetnu.iso`, or with the names of some
of its cases. What the virtual machine plays is recorded outside of it: the tones must
have the right pitch and length, without a gap. The board's sound and AC'97 need no
special QEMU. Displays with loudspeakers need `dev-testhdmi.c`, the codec of a graphics
card (`vid=` says whose), and `edid-audio.patch`, with which QEMU's display says that it
has loudspeakers when `QEMU_EDID_AUDIO=1` is set; the microphones of AMD laptops need
`dev-testacp.c`. Copy both files to `hw/audio/`, name them in its `meson.build` beside
`hda-codec.c`, and apply the patch. What a real chip would not accept is printed as
`hdmi: ERROR` and `acp: ERROR`, and fails the case. `snd.display=any` on the kernel
command line takes any graphics card for the one that a display's codec belongs to, and
`snd.display=sockets` also believes the codec alone about how many displays there are:
for these tests only. `SOF_FIRMWARE=.../lib/firmware/intel` (of the package `sof-firmware`)
with `dev-testsof.c` and `dev-testace.c` (below) adds the microphones behind Intel's DSPs,
`dev-testaudio.c` in `hw/usb/` a USB headset.

`tests/qemu/sensors.py` reads the temperatures of a simulated thermal zone and an NVMe disk.

The microphones behind Intel's audio DSP have `dev-testsof.c`: copy it to
`hw/audio/` and include it at the end of `intel-hda.c`. It takes the real
firmware image, checks every message as the firmware would, and plays a tone on
each microphone. Put `sof-tgl.ri` in `build/test/progs/bin` before
`tests/progs/build.sh`, make the ACPI table with
`python3 tests/qemu/nhlt.py nhlt.bin`, and run `tests/qemu/microphones.txt` with
`-acpitable sig=NHLT,data=nhlt.bin -device intel-hda-dsp,id=h -device
hda-output,bus=h.0`. `fail=N` and `crash=N` on the device break it on purpose.
`dev-testace.c`, included after it, is the newer DSP of Meteor Lake (`intel-hda-ace`;
`chip=0x7728` is Arrow Lake's). Its driver takes the setup of the microphones from the
table: `nhlt.py nhlt.bin 2 2 4` writes one with setups for two and for four channels.

Touchpads have `dev-testpad.c`, an I²C controller as in Intel's chipsets with a
Precision Touchpad on it, on which two fingers move. ACPI has to say that it is
there: `python3 tests/qemu/ssdt.py ssdt.bin` writes the table. Then

    -acpitable sig=SSDT,rev=2,data=ssdt.bin -device testpad,addr=0x15

and `tests/qemu/touchpad.txt`. What a real touchpad would not accept is printed
as `pad: ERROR`. `ssdt.py ssdt.bin 22` and `gsi=22` connect its interrupt to an
input of the I/O APIC (without them the kernel has to ask by the clock);
`ssdt.py ssdt.bin 40 amd` or `40 tgl` (and `edge`) with `gpio=amd` or `gpio=tgl`
connects it to a pin of a GPIO controller instead, and with `deaf=60` no interrupt
comes after the first 60; `tests/qemu/padsleep.txt` is for all of these;
`vendor=0x1234` is another maker's; `noaddr=1300` leaves the controller without
an address for the first 1300 ms, as the firmware of some laptops does.
`screen=1` (and `ssdt.py ssdt.bin 40 screen`) puts a touch screen beside it on
the same controller: `tests/qemu/touchscreen.txt`, with a sleep in the middle.

Realtek's card readers (`rtsx`) are not simulated; everything above that driver is tried with
`tests/qemu/sdcard.txt`: `bsdmmc` on the command line gives QEMU's SDHCI to OpenBSD's `sdhc`.

USB serial adapters: `tests/qemu/serial/run.sh ISO` has QEMU's (an FTDI) with an
echo at its other end; `tests/progs/serial.c` sends 400 KB both ways at once,
does not read for a while, tries the requests of Linux, and has it pulled out.

Game controllers, pens, touch screens and `/dev/uinput` are checked by
`tests/progs/inputdev.c` (`tests/qemu/inputdev.txt`), which makes the devices
itself through `/dev/uhid`. Microsoft's controllers speak a language of their
own: `dev-testxpad.c` is one, `-device usb-testxpad,kind=N` with 0 for a wired
Xbox 360 controller, 1 for the receiver of the wireless ones and 2 for an Xbox
One; `tests/qemu/xpad.txt` prints what the system gets of it.

The reports of HID devices as they are (`/dev/hidrawN`) are checked by
`tests/progs/hidraw.c` (`tests/qemu/hidraw.txt`) with `dev-testhid.c`, which is
something like a security key: `-device usb-testhid`.

USB disks that take several commands at a time (`tests/qemu/uas.txt`) are QEMU's
own `usb-uas`. `dev-testuas.c` is one that fails on purpose while it works:
`-device usb-testuas,how=N,fail=M` does it at the M-th transfer, in one of the
ways that the file lists; `plain=off` takes the bulk-only transport away from it,
to which the kernel goes back otherwise (`tests/qemu/uas-fail.txt`).

`python3 tests/qemu/usb_test.py ISO [CASE...]` runs all of these that hang on
USB, two at a time, and says of each whether it was right (`-l` lists them;
`QEMU=` one with the simulated devices, `KEEP=DIR` keeps the logs).

A whole laptop, to look at Plasma's power pages, is `dev-testlaptop.c`: battery,
mains, lid and what an ASUS switches by WMI. Its table comes from
`python3 tests/qemu/ssdt-laptop.py laptop.bin`; then

    -acpitable sig=SSDT,rev=2,data=laptop.bin -device testlaptop,id=lap

and in QEMU's monitor `qom-set /machine/peripheral/lap charge 6000` empties the
battery (of 50000), `mains 1` and `state 2` plug it in. What the system sets
(`limit`, `profile`, `light`) is printed on standard error.

With `ec` after the file name the battery and the mains are behind an embedded
controller that needs `ecdelay=` microseconds for each byte, as in real laptops;
`tests/qemu/ec.txt` measures how much of that everybody else feels.

`devices/cpu-pstate.patch` gives QEMU's processors the registers for their
frequency (`QEMU_PSTATE=intel`, `nehalem`, `silver`, `amd`, `cppc`) and prints
what is written there: `tests/qemu/cpufreq.txt`.

Intel's newer graphics (the `xe` driver) have `dev-testxe.c`, a card with the
parts that a driver without a display talks to: two GTs, page tables, the GuC
with its mailbox and command buffers, interrupts, and engines that run copies,
fills and stores. `devid=` picks the chip: `0x64a0` Lunar Lake, `0xe20b,vram=1G`
Battlemage, `0xb080` Panther Lake, `0x9a49` Tiger Lake. It draws nothing.
`python3 tests/qemu/devices/mkxefw.py DIR` writes firmware files with valid
headers and no code. `tests/qemu/xe.txt` then loads the driver and runs
`tests/progs/xetest.c`: buffers, mappings, copies, fences, 500 batches in a row,
a batch that hangs, and one program that wants all the memory. What a real card would not accept is printed as
`xe: ERROR`.

The older `i915` driver runs on the same card with `devid=0x9a49` and
`i915.enable_guc=3` on the kernel's command line (the card has no execution
lists of its own): `tests/qemu/i915.txt`, with `tests/progs/i915test.c` and
`tests/progs/drmabi.c`, both also built for 32 bits, where the structures of the
requests are laid out differently.

`tests/qemu/gfx.sh [ISO] [TEST...]` makes the disk and runs all of these, and the test
of a second GPU's power below.

What programs may do to each other through `/dev/dri/card0` needs no simulated card:
`tests/qemu/drmown.txt` (buffers, framebuffers, the display, sizes and memory) and
`tests/qemu/handover.txt` (tnu-logind gives the display to the next compositor
while the last one still runs) go with bochs and, with the kernel option
`gfx=safe`, with the simple display driver; so does `tests/qemu/drmvt.txt` (to a
text console and back). `tests/qemu/drmtime.txt` measures the
clock the drivers wait by, with a module made by `tests/kmod/drmtime.py`;
`tests/qemu/gfxlag.txt` prints how long graphics keep the other programs waiting,
to compare two kernels in turns on the same machine.

NVIDIA's cards of the Kepler generation (the `nouveau` driver) have
`dev-testnv.c`: `-device nvidia-test`, with a video BIOS made on the spot, timers,
interrupts, page tables, channels with semaphores and a copy engine, a monitor
that answers over I2C, and a display that shows its picture in a console of
QEMU's (`id=nv`, then `screendump FILE nv` in the monitor). It draws nothing by
itself. `tests/qemu/nouveau.txt` loads the driver and runs
`tests/progs/nouveautest.c`: copies both ways, more buffers than the card has
memory, the older and the newer way to hand in commands, page flips and a cursor,
the card's memory while another program maps buffers, and two programs at once
(with `-smp 4`: with one processor they take turns and nothing can go wrong).
Driver mistakes are printed as `nv: ERROR`. Newer cards need NVIDIA's firmware on
the card, which nothing here simulates.

The display of virtual machines (the `virtio_gpu` driver) is QEMU's own
`virtio-vga` or `virtio-gpu-pci`; a host that also draws is simulated by
`dev-testvgpu.c` (copied to `hw/misc/`, with `system_ss.add(files('dev-testvgpu.c'))`
in its `meson.build`): `-vga none -device virtio-gpu-test-pci,id=vg,gl=on,hostmem=64M`
takes contexts, resources, commands, blobs and mappings, draws nothing, and prints
what a real host would not accept as `vgpu: ERROR`.

- `tests/progs/virgltest.c` asks the driver for all it has, and for much that it must
  refuse; `virgltest limits` takes as much memory as it gets, through several open files.
- `tests/qemu/virtgpu.sh ISO [CASE...]` says "all passed" or what failed: `test` (that
  program on every kind of the device), `safe` (`gfx=safe`: it counts the pictures that
  reach the host, and looks at the text and the blue screen), `crash` (the driver fails
  as it starts), `size` (the window changes its size, by `vncsize.py`).
- `tests/qemu/virtgpu-faults.sh ISO` breaks the simulated host in every way it knows,
  from the start and while a picture is shown: no answers, late ones, wrong ones, a
  storm of changes. The machine has to live on, and to work again afterwards. A host
  that only has long work to do must not be taken for a dead one (`virgltest long`),
  and one that stays dead must not keep our memory (`virgltest dead`).
- `tests/qemu/sleep-often.txt`: ten suspends in a row.
- Real OpenGL needs a QEMU with virglrenderer (`-device virtio-vga-gl -display
  egl-headless`) and Mesa in the guest: `tests/qemu/gldisk.py universev2/out OUT.img
  --with build/test/progs/gl` makes a disk with both, on which `glcube` draws and
  looks at what came out. `tests/qemu/vncsee.py` keeps what a viewer sees, with the
  pointer; the monitor's `screendump` cannot.

USB devices that fail have `dev-testkbd.c`, a keyboard whose first `fail=N`
control transfers end in an error and whose every `ioerr=N`th or `stall=N`th
report does too. It prints what its lamps show. `tests/qemu/usb.txt` puts
several of them on two controllers and behind a hub.

`dev-testmouse.c` is a gaming mouse that is a keyboard with numbered reports as
well (`tests/qemu/mouse.txt`); with `boot=1`, `boot=2` or `full=1` it has the faults of
others (`tests/qemu/mousedown.txt`). `dev-testphone.c` is a phone with four
configurations that leaves the bus when it is told to change too often
(`tests/qemu/phone.txt`). A card whose interrupts never arrive is had by
booting with `irq.lose=` and the name of its driver (`tests/qemu/lostirq.txt`).
With `apple=1` the phone is an iPhone, with `apple=2` one of the newer kind, which
puts many frames in a transfer (`tests/qemu/iphone.txt`). `dev-teststick.c` is a
Wi-Fi adapter that begins as a CD (`tests/qemu/stick.txt`), `dev-testwifi.c` a PCI
card with any number whose registers answer nonsense (`tests/qemu/deadwifi.txt`).
`dev-testath.c` is a Qualcomm QCA6174 as the driver `ath10k` sees it, down to the
rings of its copy engines, with an access point with WPA2 and an open one behind it that lead to
a `-netdev` of QEMU (`tests/qemu/ath10k.txt`): it says what the driver does wrong on
stderr (`ath: ERROR`); with `msi=0` no interrupt ever arrives, with `crash=4000` its firmware
fails 4 s after each association.
`dev-testmtk.c` is the same for MediaTek (`tests/qemu/mtk.txt`): an MT7921, or with
`device=` an MT7902 (`0x7902`), MT7925 (`0x7925`) or MT7927 (`0x7927`), driven by `mt76`
(with `mt76=off` on the boot line the MT7921 is driven by `mwx`). `gen=5` to `gen=7` choose how
the access point sends, `crash=6000` has the firmware fail once 6 s after the association,
together with `silent=1` without a word, `msi=0` takes the interrupts away.
The access point is `testap.h`, the same for both.
`dev-testyt.c` is a Motorcomm YT6801, a wired card (`tests/qemu/yt6801.txt`): with `msi=0` its interrupts are
lost, with `hang=300` its transmitter stops once after 300 frames, with `nomac=1` it has no address of its own.
`dev-testrse.c` is a Realtek RTL8191SE (or 8192SE with `chains=22`) with the driver `rse` and two access points
(`tests/qemu/rse.txt`); `fw=` compares the firmware that arrives with the file, `radio=0` is the switch of the laptop.
`dev-testgve.c` is Google's virtual card with the driver `gve` (`tests/qemu/fbsd.txt`), one of those that
come from FreeBSD; and `testid`, a card with any number that does not answer (`tests/qemu/deadnic.txt`).
`dev-testmbim.c` is a modem of the mobile network (MBIM) with its card and its operator: `pin=`, `apn=`,
`user=`, `password=`, `abroad=on`, `nosim=on`, `switch=on`, and `dell=on` for one with two
configurations. `tests/qemu/mbim.txt` and `mbim-dell.txt`.

`dev-testusbeth.c` is a USB Ethernet adapter: `chip=0x9200` (WCH CH9200), `0x9601`, `0x9620` (Davicom)
or `0x9700` (CoreChip); `yt6801.txt` does for them too.
`dev-testbrcm.c` is the same for Broadcom's BCM4313, or
BCM43224 with `chip=43224`, and the driver `brcmsmac` (`tests/qemu/brcmsmac.txt`; `brcmsmac-load.txt`
moves 60 MB each way): the cores of the chip, its SPROM or fuses (`otp=1`), microcode, shared
memory and rings, the PHY as registers. `loss=9` loses every 9th frame, `air=30` makes the air
slow enough for aggregates (`brcmsmac-many.txt`), `irq=0` is without interrupts, `runts=1` sends
what is no frame, `gone=6000` takes the card away while it is in use (`brcmsmac-gone.txt`).
`dev-testiwl.c` is the same for Intel's BE200 and the
driver `iwlwifi` (`tests/qemu/iwlwifi.txt`; start `tests/qemu/file_server.py 9590` first, from
which it takes 60 MB and to which it sends them back). `swap=7` changes the order of
frames, `amsdu=5` packs some together and sends them twice, `wide=1` makes the channel
160 MHz wide (`wifi status` then says 1921 Mbit/s), `vectors=0` leaves it one
interrupt, `irq=0` none. `tests/qemu/iwlfail.txt` checks that the connection comes back by
itself: with `crash=4000,crashes=3` the firmware fails, with `mute=45` it falls silent, with
`away=8000` the access point is gone for 12 s. `tests/qemu/iwlsleep.txt` puts the computer to sleep. The firmware itself does not run in it: the
file `iwlwifi-gl-c0-fm-c0-c101.ucode` has to be in `/lib/firmware/intel/iwlwifi`, but what
answers is the simulator.
`dev-testrtl.c` is six Realtek cards for `rtw88`: `chip=8812ae`, `8821ae`, `8723be`, `8192ee`,
`8821ce` or `8822ce` (`tests/qemu/rtl.txt`, with `tests/qemu/sum_server.py` at port 9790 of the computer; mistakes of
the driver as `rtl: ERROR`). `lose=50` loses every 50th interrupt, `msi=0` all that are messages, `intx=1` uses the old
wire, `hang=1` stops the sender once; `rtlcrash.txt` has the firmware fail three times (`crash=8000`), `rtlwait.txt` looks
whether the system stands still while the driver waits (`full=1`), `spurious.txt` touches the wire without a reason (`intx=2`).
`devices/xhci-faults.patch` gives QEMU's xHCI controller what real ones have:
with `XHCI_TDSIZE=1` it goes by "TD Size", and a transfer that says too early
that nothing comes after a piece is never heard of again; with
`XHCI_LOSE=FROM:MANY` so many transfers of bulk pipes get lost, until a port is
reset (`tests/qemu/usb_test.py ISO usb-tdsize usb-lost-write usb-lost-read
usb-lost-all`).

`devices/ps2-pad.patch` makes QEMU's PS/2 mouse a touchpad of Synaptics or Elantech
(`tests/qemu/ps2pad.txt`).

`tests/qemu/cgroup.txt` checks control groups (`tests/progs/cgroup.c`), and
`dev-testgpu.c` is the discrete GPU of a laptop, as far as its power goes: PCI
Express, D3hot, a supply that the ACPI table of `tests/qemu/ssdt-gpu.py`
switches, a reset. What a careful driver does not do is printed as `gpu: ERROR`.
`tests/qemu/gpupower.txt` finds it off (nobody uses it), switches it on and off,
and sleeps with it. The same ACPI table has the device that tells the platform's
conditions for deep sleep (`PNP0D80`). With the package
`nvidia-firmware` in the guest, `tests/progs/nvtest.c` starts NVIDIA's driver on
it, which gets as far as the card's BIOS.

`tests/progs/rt.c` checks real-time priorities: who goes first, who may ask for
them, that they are not handed on, and that programs which never stop do not take
everything.

`tests/progs/latency.c` measures how late sleeps, wake-ups, pictures and input are,
alone and beside programs that compute, and how many interrupts a quiet machine
takes. `times.c` checks what waits for time or for a signal, `fair.c` how the
processors are shared (nice, control groups, sleepers, new programs), `futex.c` who
is woken first, `left.c` what the end of a thread leaves in its memory, also when
that is slow. Each has a script of its name in `tests/qemu`. Compare measurements only
with those of another kernel at the same time on the same computer: when it has much
else to do, the virtual processors stand still for tenths of a second.

`tests/progs/uevent.c` prints the messages about devices that come and go.

`tests/qemu/run.sh ISO SCRIPT [QEMU ARGS]` runs a script and keeps the log in
`build/test`. `REPO=all` serves `universev2/out` to the guest on port 4758;
`REPO=20` breaks the downloads after 20 packages. The first lines of each script
in `tests/qemu` say how to run it: `bootd` (services), `setup-server`,
`setup-roles`, `setup-files` (Samba), `setup-offline`, `setup-tui`,
`setup-firewall` (needs tnufw), `firstboot-1` to `-4` and `firstboot-desktop`
(an installed disk), `desktop-switch`, `kernel-server`, `desktop-ready`.

## Network, firewall and kernel profiles

`tests/qemu/net_test.py [--iso FILE] SUITE...` boots its own machines and checks
them from inside and from the host; `--help` lists the suites. It needs `zig`
(for the static test program `tests/net/nettest.c`) and `mke2fs`. The rule
parser and the fragment reassembly also run on the build host:

```
rustc --edition 2021 --test tests/net_units.rs -o build/net_units && build/net_units
```

## VirtIO devices

`tests/qemu/virtio_test.py [--iso FILE] SUITE...` does the same for the
paravirtual devices (`docs/virtual-machines.md`): every device on the modern
and the legacy transport, 4Kn, read-only and 3 TiB disks, data compared with
the image on the host, host I/O errors and timeouts (blkdebug, throttling),
TCP in both directions, link changes, and installations to virtio-blk and
virtio-scsi disks that are then booted under SeaBIOS and OVMF. `--help` lists
the suites; each invocation uses four ports from `QS_PORT` (default 4810), so
several can run at once:

```
QS_PORT=4810 tests/qemu/virtio_test.py devices:modern &
QS_PORT=4814 tests/qemu/virtio_test.py devices:legacy &
QS_PORT=4818 tests/qemu/virtio_test.py install:blk-bios install:blk-uefi
```

The guest side is `tests/virtio/vtest.c` (static, built with `zig cc`).

## Slow disks and power cuts

`python3 tests/qemu/efimap/run.py ISO KERNEL` starts with UEFI and moves the
firmware's memory map to memory that the bootloader does not map, with QEMU's
debugger, as some laptops have it. With `sse` after the kernel, the firmware's
functions for its variables use the registers of SSE instead.

`QEMU=... tests/qemu/ahci/run.sh ISO` reads and writes on SATA controllers that
behave like those of 2005 to 2010: 32-bit memory only, disks that spin up when
they are told to, firmware that names no ports, and more. It needs a QEMU built
with `tests/qemu/devices/ahci-old.patch`.

`python3 tests/qemu/laststop/run.py ISO KERNEL` stops the kernel on purpose while
it starts: the next start has to be a careful one, and only the third careful one
goes without the network cards.

`tests/qemu/powercut.py ISO [KIND...]` kills the machine in the middle of
writing, on a disk slowed down to 20 MB/s (SATA, NVMe, virtio-blk and USB unless
some are named). Then `e2fsck` looks at the file system, and every file for which
`fsync` had returned must have its contents.

`tests/volumes/rounds.sh DEVICE TYPE NAME SECONDS`, run in the system on several
disks at the same time, writes files that grow together, unmounts, mounts again
and compares; the `fsck` of each file system has the last word.
`tests/foreign-fs/run.sh DIR` compares Btrfs and XFS disks made by Linux with
what the same code reads from them on the host.

How long a slow disk makes *other* programs wait is seen with a disk that QEMU
slows down (`-drive ...,throttling.bps-write=10000000`), a program that wants to
run every few milliseconds, and `/proc/lock_stat`, which tells who held the
kernel lock for how long (reading it starts it afresh). Use `ide-hd`, `nvme` or
`usb-storage`: QEMU's SD host controller writes in the machine's own time, so
there the whole machine stands still, whatever the kernel does.

## In the system

- `ktrace NAME` logs every syscall of processes whose name starts with NAME
  to the kernel log; `ktrace NAME:16,257` only those syscall numbers;
  `ktrace off` stops it. Read the result with `dmesg`.
- `wlansim` on the kernel command line (boot menu: "WiFi test radio") gives
  `wlan0` with simulated open, WPA2 and WPA3 access points; see `docs/wifi.md`
  and `tests/qemu/wifi.txt`. With `wlaneap` too there is an access point that asks for a user name:
  `tests/eap/disk.py` makes the server for it, `tests/qemu/eap.txt` is the test. With `wlanowe` there are
  networks of the kind Enhanced Open (`tests/qemu/owe.txt`), with `wlanroam` two access points of one
  network, the first of which gets weak (`tests/qemu/roam.txt`).
- `/proc/wlandevs`, `/proc/partitions`, `/proc/rootimage`, `/proc/pci` show
  what the drivers found.

The `build-and-release` GitHub workflow runs `tools/ci/smoke.txt` against every
build: it boots the ISO, logs in and checks `tnu-update status` and the tools.
