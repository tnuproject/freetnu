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

`tests/qemu/devices` has devices that QEMU does not: `dev-testcam.c` is a USB
camera whose picture `tests/progs/camera.c` can check pixel by pixel. Copy the
file to `hw/usb/` of QEMU's sources, add it beside `dev-wacom.c` in
`hw/usb/meson.build`, and build with `--target-list=x86_64-softmmu`. Then set
`QEMU` as above and run `tests/qemu/camera.txt`.

Bluetooth has a simulated controller, `tests/qemu/devices/dev-testbt.c`, built
into QEMU the same way. The radio behind it and the devices around it (a mouse,
a keyboard that wants a code, headphones, a phone) are `tests/qemu/btsim.py`;
`python3 tests/qemu/bluetooth.py build/freetnu.iso` pairs with all of them and
checks the loading of Intel's and Realtek's firmware.

The microphones behind Intel's audio DSP have `dev-testsof.c`: copy it to
`hw/audio/` and include it at the end of `intel-hda.c`. It takes the real
firmware image, checks every message as the firmware would, and plays a tone on
each microphone. Put `sof-tgl.ri` in `build/test/progs/bin` before
`tests/progs/build.sh`, make the ACPI table with
`python3 tests/qemu/nhlt.py nhlt.bin`, and run `tests/qemu/microphones.txt` with
`-acpitable sig=NHLT,data=nhlt.bin -device intel-hda-dsp,id=h -device
hda-output,bus=h.0`. `fail=N` and `crash=N` on the device break it on purpose.

Touchpads have `dev-testpad.c`, an I²C controller as in Intel's chipsets with a
Precision Touchpad on it, on which two fingers move. ACPI has to say that it is
there: `python3 tests/qemu/ssdt.py ssdt.bin` writes the table. Then

    -acpitable sig=SSDT,rev=2,data=ssdt.bin -device testpad,addr=0x15

and `tests/qemu/touchpad.txt`. What a real touchpad would not accept is printed
as `pad: ERROR`. `ssdt.py ssdt.bin 22` and `gsi=22` connect its interrupt to an
input of the I/O APIC (without them the kernel has to ask by the clock);
`vendor=0x1234` is another maker's; `noaddr=1300` leaves the controller without
an address for the first 1300 ms, as the firmware of some laptops does.

A whole laptop, to look at Plasma's power pages, is `dev-testlaptop.c`: battery,
mains, lid and what an ASUS switches by WMI. Its table comes from
`python3 tests/qemu/ssdt-laptop.py laptop.bin`; then

    -acpitable sig=SSDT,rev=2,data=laptop.bin -device testlaptop,id=lap

and in QEMU's monitor `qom-set /machine/peripheral/lap charge 6000` empties the
battery (of 50000), `mains 1` and `state 2` plug it in. What the system sets
(`limit`, `profile`, `light`) is printed on standard error.

Intel's newer graphics (the `xe` driver) have `dev-testxe.c`, a card with the
parts that a driver without a display talks to: two GTs, page tables, the GuC
with its mailbox and command buffers, interrupts, and engines that run copies,
fills and stores. `devid=` picks the chip: `0x64a0` Lunar Lake, `0xe20b,vram=1G`
Battlemage, `0xb080` Panther Lake, `0x9a49` Tiger Lake. It draws nothing.
`python3 tests/qemu/devices/mkxefw.py DIR` writes firmware files with valid
headers and no code. `tests/qemu/xe.txt` then loads the driver and runs
`tests/progs/xetest.c`: buffers, mappings, copies, fences, 500 batches in a row,
and a batch that hangs. What a real card would not accept is printed as
`xe: ERROR`.

The older `i915` driver runs on the same card with `devid=0x9a49` and
`i915.enable_guc=3` on the kernel's command line (the card has no execution
lists of its own): `tests/qemu/i915.txt`, with `tests/progs/i915test.c` and
`tests/progs/drmabi.c`, both also built for 32 bits, where the structures of the
requests are laid out differently.

NVIDIA's cards of the Kepler generation (the `nouveau` driver) have
`dev-testnv.c`: `-device nvidia-test`, with a video BIOS made on the spot, timers,
interrupts, page tables, channels with semaphores and a copy engine, a monitor
that answers over I2C, and a display that shows its picture in a console of
QEMU's (`id=nv`, then `screendump FILE nv` in the monitor). It draws nothing by
itself. `tests/qemu/nouveau.txt` loads the driver and runs
`tests/progs/nouveautest.c`: copies both ways, more buffers than the card has
memory, the older and the newer way to hand in commands, page flips and a cursor.
Driver mistakes are printed as `nv: ERROR`. Newer cards need NVIDIA's firmware on
the card, which nothing here simulates.

USB devices that fail have `dev-testkbd.c`, a keyboard whose first `fail=N`
control transfers end in an error and whose every `ioerr=N`th or `stall=N`th
report does too. It prints what its lamps show. `tests/qemu/usb.txt` puts
several of them on two controllers and behind a hub.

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

`tests/qemu/powercut.py ISO [KIND...]` kills the machine in the middle of
writing, on a disk slowed down to 20 MB/s (SATA, NVMe, virtio-blk and USB unless
some are named). Then `e2fsck` looks at the file system, and every file for which
`fsync` had returned must have its contents.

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
  and `tests/qemu/wifi.txt`.
- `/proc/wlandevs`, `/proc/partitions`, `/proc/rootimage`, `/proc/pci` show
  what the drivers found.

The `build-and-release` GitHub workflow runs `tools/ci/smoke.txt` against every
build: it boots the ISO, logs in and checks `tnu-update status` and the tools.
