# When something goes wrong

## It does not start

| What you see | Try |
|---|---|
| No FreeTNU menu | turn Secure Boot off; choose the disk or stick in the firmware's boot menu |
| It stops with messages on screen | the entry *verbose boot* of the menu, and take a photo of the last lines |
| A black screen after the messages | *safe graphics* |
| It stops at USB, or restarts | *safe mode* |
| It worked before an update | *previous kernel*, then `sudo tnu-update rollback` |
| None of it helps | *recovery*: the system as it was installed, in memory |

Words can be added to the command line for one start: press `E` on an entry of
the menu, change the line that begins with `cmdline`, and press F10.

### It started by itself again, and something is missing

A computer that stops within the first two minutes starts again more
carefully: without the graphics driver, sound and the deep ways to save
power. If it stops once more, also without network cards, battery, touchpad
and all processors but one; and if that does not help either, the page with
the reason stays on the screen. `cat /proc/driver/failed` shows why the last
start stopped. After a careful start that went well the next one is an
ordinary one again; when that stops too, FreeTNU stays careful until there is
another version of the kernel. `careful=0` on the command line forgets all of
it. (This needs UEFI, which keeps the note while the computer is off.
Without it the page stays the first time.)

## A forgotten password

1. In the boot menu, press `E` on the first entry.
2. In the line that begins with `cmdline`, change `init=/sbin/bootd` to
   `init=/bin/tsh`, and press F10. A shell starts, as root, without a login.
3. `passwd NAME`
4. `sync`, then `reboot -f`

Whoever can do this has the computer in their hands. A password in the
firmware settings, and one for its boot menu, keep others from it.

## The desktop does not appear

Ctrl+Alt+F2 leads to a text console, Ctrl+Alt+F1 back. Then:

    bootctl status sddm
    bootctl logs sddm -n 50
    invidio check

`sudo bootctl restart sddm` starts the login screen again. If a graphics driver
is to blame, `sudo invidio setup --driver software` goes without.

## No network

    ip addr                 # is there a card, and has it an address?
    wifi hw                 # Wi-Fi: is there a driver, did its firmware load?
    bootctl logs network
    dmesg | grep -i -E 'firmware|eth|wlan'

## A program does not start

Run it in a terminal and read what it says. `not found` for a file that is
there means that its loader is missing: programs built for musl (Alpine Linux)
need theirs, 32-bit ones `sudo tpkg install lib32-glibc`. `Function not
implemented` names something the kernel does not have yet: please report it,
with the output of `ktrace PROGRAM`.

## The computer stopped answering

What the kernel says is written to `/var/log/kernel.log` every five seconds. If
the computer had to be switched off, the messages of the time before are in
`/var/log/kernel.log.1` after the next start:

    sudo tail -n 50 /var/log/kernel.log.1

Lines with `lockup:` name the part of the kernel that kept everything else
waiting. If it happens with an NVIDIA card, start once with `nvidia=off` (boot
menu, Edit) to see whether it is the card.

## Words that switch power saving off

If the computer hangs or a device is gone after sleep or while nothing happens,
these words on the command line (above: press `E`) tell which part it is:

| Word | |
|---|---|
| `gpu.rest=off` | a graphics card nobody uses stays on |
| `d3cold=off` | graphics cards keep their supply |
| `cstate=1` | idle processors only pause |
| `tick=1` | the clock ticks a thousand times a second, always |
| `vdso=off` | programs ask the kernel for the time |
| `sci=off` | asleep, the firmware is asked once a second instead of listened to |

## Reporting a problem

    sudo tnu-report

writes one file about the computer and what the kernel said. Read it, take out
what is private, and attach it to an
[issue](https://github.com/tnuproject/freetnu/issues) together with what you
did, what you expected and what happened. Reports from real computers are what
helps most now.
