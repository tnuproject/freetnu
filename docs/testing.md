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

`tests/qemu/run.sh ISO SCRIPT [QEMU ARGS]` runs a script and keeps the log in
`build/test`. `REPO=all` serves `universev2/out` to the guest on port 4758;
`REPO=20` breaks the downloads after 20 packages. The first lines of each script
in `tests/qemu` say how to run it: `bootd` (services), `setup-server`,
`setup-roles`, `setup-files` (Samba), `setup-offline`, `setup-tui`,
`setup-firewall` (needs tnufw), `firstboot-1` to `-4` and `firstboot-desktop`
(an installed disk), `desktop-switch`, `kernel-server`, `desktop-ready`.

## In the system

- `ktrace NAME` logs every syscall of processes whose name starts with NAME
  to the kernel log; `ktrace NAME:16,257` only those syscall numbers;
  `ktrace off` stops it. Read the result with `dmesg`.
- `wlansim` on the kernel command line (boot menu: "WiFi test radio") gives
  `wlan0` with simulated WPA2 and open access points; see `docs/wifi.md`.
- `/proc/wlandevs`, `/proc/partitions`, `/proc/rootimage`, `/proc/pci` show
  what the drivers found.

The `build-and-release` GitHub workflow runs `tools/ci/smoke.txt` against every
build: it boots the ISO, logs in and checks `tnu-update status` and the tools.
