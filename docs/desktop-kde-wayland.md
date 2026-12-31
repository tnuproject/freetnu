# KDE Plasma, SDDM and Firefox on Wayland

How the desktop edition is put together. For using it, see the
[handbook](handbook/01-introduction.md).

![Plasma on FreeTNU](screenshots/plasma-desktop.png)

## Desktop ISO

```bash
make iso-desktop        # build/FreeTNU-<version>-x86_64-kde-desktop.iso, about 1.1 GB
```

It contains the normal live system plus these packages, already installed:
KWin, Plasma (workspace and desktop), SDDM with the Breeze theme, Konsole,
Dolphin, System Settings, Firefox, Mesa (llvmpipe), D-Bus and fonts.
At first boot `tpkg triggers` builds the caches (GSettings schemas, MIME
database, fonts, pixbuf loaders), which takes a minute. Then bootd starts
SDDM.

Requirements: **at least 4 GB of RAM**. The live system runs from memory: its
files stay packed there and are read when they are needed.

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
| Display | with a driver for the graphics chip, that driver's `/dev/dri/card0`; KWin and programs then draw with it through Mesa |
| Without one | KWin with OpenGL compositing on the processor (`KWIN_COMPOSE=O2`), Mesa llvmpipe (`LIBGL_ALWAYS_SOFTWARE=1`), QtQuick's software renderer. `invidio boot` decides which |
| Seat, devices | `tnu-logind`: the subset of `org.freedesktop.login1` that KWin and SDDM use (TakeControl, TakeDevice, sessions, seats, power off and reboot) |
| D-Bus | `dbus-daemon --system`, started by bootd |
| Power | `tnu-upowerd`: UPower and power-profiles-daemon |
| Permissions | `tnu-polkitd`: PolicyKit; the window that asks for the password is Plasma's own |
| Bluetooth | `tnu-btd`, with the D-Bus interface of BlueZ |
| Network | `tnu-nmd`, with the D-Bus interface of NetworkManager |
| Sound | PipeWire and WirePlumber on ALSA |
| Input | evdev devices for libinput. While a compositor owns the display, the keyboard no longer also types into the text console |
| Login | SDDM. PAM checks passwords through `tnu-checkpass` (FreeTNU `$tnu$` hashes). A PAM session helper creates `/run/user/<name>` (`XDG_RUNTIME_DIR`) |
| Environment | `/etc/xdg/plasma-workspace/env/10-freetnu-graphics.sh`, also applied to SDDM sessions by `/usr/libexec/freetnu-wayland-session` |
| Firefox | native Wayland, with its sandboxes on (seccomp filters and namespaces) |

## Starting Plasma by hand (without SDDM)

From a text console as root, with the packages installed:

```sh
mkdir -p /tmp/xdg && chmod 700 /tmp/xdg && export XDG_RUNTIME_DIR=/tmp/xdg
. /etc/xdg/plasma-workspace/env/10-freetnu-graphics.sh
dbus-run-session startplasma-wayland
```

## Known limits

- Without a graphics driver everything is drawn by the processor: smooth enough
  for work, slow for video and 3D.
- One graphics card at a time drives screens.
