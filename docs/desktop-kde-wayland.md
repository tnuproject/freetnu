# KDE Plasma, SDDM and Firefox on Wayland

**Status:** KDE Plasma 6 starts on FreeTNU: KWin on Wayland, wallpaper,
panel and system tray (tested in QEMU, screenshot below). The SDDM greeter
starts through KWin. Firefox and the full login flow through SDDM are in
progress. No GPU acceleration yet: everything renders in software.

![Plasma on FreeTNU](screenshots/plasma-desktop.png)

## Desktop ISO

```bash
make iso-desktop        # build/FreeTNU-<version>-x86_64-kde-desktop.iso, about 900 MB (gzip-compressed root)
```

It contains the normal live system plus these packages, already installed:
KWin, Plasma (workspace and desktop), SDDM with the Breeze theme, Konsole,
Dolphin, System Settings, Firefox, Mesa (llvmpipe), D-Bus and fonts.
At first boot `tpkg triggers` builds the caches (GSettings schemas, MIME
database, fonts, pixbuf loaders), which takes a minute. Then bootd starts
SDDM.

Requirements: **at least 8 GB of RAM**. The live system runs from memory.
After `sysinstall` the system is on disk and RAM matters much less.

## Installing on a FreeTNU system (real hardware)

On a system installed with `sysinstall` (or on the live system, with enough RAM):

1. Connect to the network: cable, or Wi-Fi with `sudo wifi scan` then
   `sudo wifi connect "<network name>"`.
2. Install everything (about 900 MB from universev2; [more](editions.md)):

   ```sh
   sudo tnu-setup desktop
   ```

3. `sudo reboot`. SDDM starts and you log in to "Plasma (Wayland)" with your
   user and password. Firefox is in the application menu.

To go back to the text login: `sudo tnu-setup minimal` (`--purge` also removes
the packages).

## How it fits together

| Piece | On FreeTNU |
|---|---|
| Display | `/dev/dri/card0`: a KMS driver over the boot framebuffer (dumb buffers, page flips, PRIME export/import) |
| Compositor | KWin with QPainter compositing (`KWIN_COMPOSE=Q`) |
| OpenGL clients | Mesa llvmpipe (`LIBGL_ALWAYS_SOFTWARE=1`); QtQuick uses its software renderer |
| Seat, devices | `tnu-logind`: the subset of `org.freedesktop.login1` that KWin and SDDM use (TakeControl, TakeDevice, sessions, seats, power off and reboot) |
| D-Bus | `dbus-daemon --system`, started by bootd |
| Input | evdev devices for libinput. While a compositor owns the display, the keyboard no longer also types into the text console |
| Login | SDDM. PAM checks passwords through `tnu-checkpass` (FreeTNU `$tnu$` hashes). A PAM session helper creates `/run/user/<name>` (`XDG_RUNTIME_DIR`) |
| Environment | `/etc/xdg/plasma-workspace/env/10-freetnu-graphics.sh`, also applied to SDDM sessions by `/usr/libexec/freetnu-wayland-session` |
| Firefox | native Wayland. Its sandboxes are off: the kernel has no seccomp filters, PID or network namespaces yet |

## Starting Plasma by hand (without SDDM)

From a text console as root, with the packages installed:

```sh
mkdir -p /tmp/xdg && chmod 700 /tmp/xdg && export XDG_RUNTIME_DIR=/tmp/xdg
. /etc/xdg/plasma-workspace/env/10-freetnu-graphics.sh
dbus-run-session startplasma-wayland
```

## Known limits

- Single CPU and software rendering: Plasma takes minutes to appear in QEMU
  on an ARM Mac (x86 emulation). On real x86 hardware it is much faster, but
  still without GPU acceleration.
- No PipeWire (audio, screen sharing), NetworkManager, UDisks2 or UPower:
  those applets stay empty. Use the `wifi` tool for networking.
- Xwayland is not installed: Wayland applications only.
- Some `kconf_update` helpers crash at exit (harmless: they are one-shot
  settings migrations).
- GPU drivers (i915, amdgpu, nouveau) would need a LinuxKPI-style layer in
  the kernel. Until then there is no hardware acceleration.
