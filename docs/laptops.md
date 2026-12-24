# Laptops

What FreeTNU does with a laptop's own hardware, where the settings are, and
where to look when something is missing. Everything here is in the kernel and
the base system; the pages in System Settings are Plasma's own.

## Battery and power

| What | In Plasma | On a terminal |
|---|---|---|
| Charge, time left, health | the battery in the panel | `cat /sys/class/power_supply/BAT0/uevent`, `upower -d` |
| Stop charging early (80 %) | System Settings → Power Management → Advanced | `echo 80 \| sudo tee /sys/class/power_supply/BAT0/charge_control_end_threshold` |
| Power profile (saver, balanced, performance) | the battery in the panel | `cat /sys/firmware/acpi/platform_profile` |
| Lid, sleep, screen off | System Settings → Power Management | |
| Panel brightness | the sun in the panel, Fn keys | `/sys/class/backlight/intel_backlight/brightness` |
| Keyboard light | System Settings → Power Management, Fn keys | `/sys/class/leds/asus::kbd_backlight/brightness` |

The kernel reads the battery, the mains adapter and the lid through ACPI (its
own AML interpreter) and tells programs when one of them changes, so nothing has
to look at them all the time. `tnu-upowerd` hands the numbers to the desktop.

A charge limit needs a laptop that can do it. For now that means ASUS models
with the usual WMI interface. The limit is set again at every boot, because many
of them forget it when they are off.

A power profile sets two things: Intel's own frequency control (all processors
with HWP) and, on ASUS laptops that have it, the switch that Fn+F also turns,
which changes the fans and the power limits.

Changing the charge limit asks for a password in a window if your account has
one. The service behind the window is `tnu-polkitd`; who may answer is what
`/etc/sudoers` says.

## Touchpad

Precision Touchpads on I²C (nearly every laptop since 2016) work with several
fingers, tapping and scrolling through libinput. The kernel finds the touchpad
in the ACPI tables, turns it on, and takes its reports by interrupt. If the
interrupt cannot be used it looks 125 times a second instead while a finger is
down.

    cat /proc/driver/touchpad

says what was found, step by step, and in the line `now:` whether it works.
If yours does not, that file is what a report needs.

Some firmware leaves the I²C controller without an address in memory, expecting
the operating system to choose one. The kernel does (`dmesg | grep placed`).

## Devices that come and go

A mouse, a disk or a monitor that is plugged in while the desktop runs is
announced on the netlink socket `NETLINK_KOBJECT_UEVENT`, in the kernel's form
(group 1) and in the one udev uses (group 2). There is no udev daemon:
`libudev-zero` listens to the kernel directly.

## A report

    sudo tnu-report

writes one file with all of the above, the ACPI devices and the kernel's
messages. Read it before you send it: it names your networks and addresses.
