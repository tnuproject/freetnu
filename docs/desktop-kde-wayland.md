# SDDM + KDE Plasma on Wayland: what it takes

**Status: not possible yet.** This page lists what is missing, in order, and
the configuration that will start SDDM with a Plasma Wayland session once the
pieces exist. What works today is X11 with light window managers
(see `docs/x11.md`).

## What Plasma on Wayland needs from the kernel

| Needed | Used by | FreeTNU today |
|---|---|---|
| DRM/KMS: `/dev/dri/card0` (mode setting, dumb buffers, page flips, DRM master) | KWin, SDDM's greeter | **missing**; only `/dev/fb0` |
| Render node `/dev/dri/renderD128` + GBM | Mesa (llvmpipe/GPU), KWin OpenGL | **missing** |
| evdev input devices | libinput | done |
| udev: sysfs for input/drm + `NETLINK_KOBJECT_UEVENT` (or libudev-zero) | libinput, KWin, Solid | partial (static sysfs, no uevents) |
| Seat/VT management (seatd or elogind; VT_SETMODE, KDSKBMODE) | KWin, SDDM | stubs only |
| `memfd_create` + file sealing | Wayland shared memory buffers | sealing yes, **memfd_create missing** |
| `timerfd`, `signalfd`, `eventfd` | Qt, KWin, wayland-server | eventfd yes; **timerfd/signalfd missing** |
| `inotify` | KDE frameworks, Qt file watching | **missing** |
| AF_UNIX `SCM_RIGHTS`, `SO_PEERCRED` | Wayland protocol, D-Bus | done |
| Threads, futexes, multi-core | Qt/KDE | threads/futexes yes, single CPU (slow) |
| Audio (PipeWire), NetworkManager | Plasma applets | none (applets just stay empty) |

In short: the big item is a **DRM/KMS driver**. The first step is a
`simpledrm`-style driver that exposes the firmware framebuffer as a KMS device
with dumb buffers. KWin can then compose in software (`KWIN_COMPOSE=Q`,
QPainter, or llvmpipe through GBM), with no GPU driver. Real GPU acceleration
needs the GPU drivers (i915, amdgpu, nouveau) through a LinuxKPI-style layer,
as FreeBSD does with drm-kmod. After that: memfd/timerfd/signalfd/inotify
(small), uevents for libudev, and a seat backend.

## Userland (universev2)

Alpine already builds Plasma 6. Once the kernel parts exist, universev2 needs
these package groups from Alpine `community`: `sddm`, `plasma-desktop`,
`kwin`, `plasma-workspace`, `breeze`, `qt6-qtwayland`, `mesa-dri-gallium`,
`mesa-gbm`, `libinput`, `seatd`, `dbus`, `elogind` or `seatd-launch`,
`linux-pam`, `xwayland`, `konsole`, `dolphin`, about 400 packages and 1.5 GB.
Add them to `packages.list` in the universev2 repository and rebuild its index.

## Target configuration (for when the pieces above exist)

`/etc/sddm.conf.d/10-wayland.conf`:

```ini
[General]
DisplayServer=wayland
GreeterEnvironment=QT_WAYLAND_SHELL_INTEGRATION=layer-shell

[Wayland]
CompositorCommand=kwin_wayland --drm --no-lockscreen --no-global-shortcuts --locale1
SessionDir=/usr/share/wayland-sessions

[Autologin]
# User=alice
# Session=plasma.desktop
```

`/etc/bootd/services/60-dbus.service`:

```ini
[Service]
Description=D-Bus system message bus
Type=simple
Exec=/usr/bin/dbus-daemon --system --nofork --nopidfile
```

`/etc/bootd/services/70-seatd.service`:

```ini
[Service]
Description=Seat management daemon
Type=simple
Exec=/usr/bin/seatd -g video
```

`/etc/bootd/services/80-sddm.service`, which replaces the text login on
tty0 (remove or rename `90-getty-tty0.service`):

```ini
[Service]
Description=SDDM display manager (Plasma Wayland)
Type=simple
Exec=/usr/bin/sddm
```

Then `sudo tpkg install sddm plasma-desktop kwin seatd dbus mesa-dri-gallium`
and a reboot would bring up SDDM with "Plasma (Wayland)" as the session.

## What you can do today

- X11 with twm/xterm (documented and tested), or other light X11 window
  managers from universev2.
- No GPU acceleration and no Wayland until the kernel items above land.
  Progress is tracked in `ROADMAP.md`.
