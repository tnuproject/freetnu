# tuxjail — Linux subsystems on FreeTNU

`tuxjail` installs complete Linux distribution userlands next to FreeTNU and
runs their programs **natively**: the FreeTNU kernel implements the Linux
x86_64 system-call ABI, so unmodified Linux ELF binaries (musl or glibc)
execute directly — no virtual machine and no instruction emulation.

```
sudo tuxjail install alpine          # Alpine 3.21 (~3 MB download)
sudo tuxjail install ubuntu          # Ubuntu 24.04 base (glibc, apt)
tuxjail shell                        # a shell inside the default subsystem
sudo tuxjail pkg alpine install wine xfce4 pipewire
sudo tuxjail export alpine wine      # `wine` is now a FreeTNU command
sudo tuxjail export-apps alpine      # every .desktop app → /Applications/.bin
tuxjail run alpine -- python3 -c 'print(42)'
```

## How it is integrated

| Shared with FreeTNU | How |
|---|---|
| your user, uid/gid, groups, `$HOME` | accounts merged into the jail's `/etc/passwd`, `/home` bind-mounted |
| files | the whole FreeTNU tree is visible at `/mnt/freetnu` |
| network | same kernel TCP/IP stack (Ethernet + Wi-Fi), `/etc/resolv.conf` kept in sync |
| X11 display | `/tmp/.X11-unix` is shared, `DISPLAY` is exported: Linux GUI apps draw on the FreeTNU X server |
| devices | the host `/dev` is bind-mounted: any device the kernel exposes (framebuffer, future DRM/sound/evdev nodes) appears in every subsystem automatically |
| commands and apps | `export` / `export-apps` create launchers on the FreeTNU PATH |

## Linux drivers (audio, Wi-Fi, GPU)

Linux *kernel* drivers cannot be loaded into a subsystem: a subsystem only
contains user-space programs. The plan for reusing Linux drivers is the
FreeBSD one — a LinuxKPI compatibility layer inside the FreeTNU kernel, so
that driver sources such as ALSA/HDA, iwlwifi and DRM/KMS can be compiled
for FreeTNU. Until that layer lands, `tuxjail status` reports which device
classes are present; user-space stacks inside a subsystem (PipeWire, Mesa,
wpa_supplicant) start working as soon as the matching device nodes exist.
