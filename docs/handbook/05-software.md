# Software

## Packages

`tpkg` installs programs from the repository *universev2*. Index and packages
are signed and checked before anything is unpacked.

| Command | |
|---|---|
| `sudo tpkg update` | fetch the list of packages |
| `tpkg search WORD` | look for one |
| `tpkg show NAME` | read about it |
| `sudo tpkg install NAME...` | install, with everything it needs |
| `sudo tpkg remove NAME...` | remove |
| `sudo tpkg autoremove` | remove what was only needed by removed packages |
| `sudo tpkg upgrade` | bring all packages up to date |
| `tpkg list --installed` | what is there |
| `tpkg files NAME` | which files belong to it |

There are two types. Most packages are put into `/usr` as on Linux. An *app*
has a directory of its own, `/apps/NAME`, and disappears without a trace when
that is removed.

The settings are in `/etc/tpkg/tpkg.conf`. With `AutoSnapshot=yes` there, `tpkg`
takes a snapshot of the system before every change, see
[Updates](07-updates.md#snapshots).

### Package files

A `.tpkg` file opens with a double click. In a terminal `sudo tpkg install
./FILE.tpkg` or simply `./FILE.tpkg` does the same. The signature of the
repository does not cover such a file, and `tpkg` says so before it goes on.

## AppImages

A double click starts an AppImage. In a terminal make it executable and run it:

    chmod +x Program.AppImage
    ./Program.AppImage

The desktop edition is ready for them; elsewhere `sudo tpkg install appimage`.
FreeTNU unpacks an AppImage the first time and keeps the copy in
`~/.cache/appimage`; `appimage-run --clean` deletes the copies.

## Programs for other distributions

The C library is glibc, as on most Linux distributions: programs made for
those run as they are, if the libraries they ask for are installed.

For software that wants a whole distribution around it there is *tuxjail*. It
puts Arch Linux or Ubuntu into a directory and runs its programs on the FreeTNU
kernel, without a virtual machine:

    sudo tpkg install tuxjail
    sudo tuxjail install ubuntu
    sudo tuxjail pkg ubuntu install build-essential
    tuxjail shell ubuntu

It is a convenience and no protection: everybody who may use `tuxjail` has the
rights of the administrator.

## Steam and Windows programs

    sudo tpkg install steam protontnu

Steam updates itself at its first start and then shows its sign-in window.
ProtonTNU is our build of Proton, which runs Windows programs, inside Steam
(Settings → Compatibility) and without it:

    protontnu run program.exe

This part is new. Games with kernel-level cheat protection cannot work. Games
need a graphics driver, see [Graphics](11-hardware.md#graphics).

## Programming

| For | Install |
|---|---|
| C and C++ | `gcc make` |
| Rust | `rust` |
| Python | `python python-pip` |
| Java | `jdk-openjdk` |
| Editors | `code` (Visual Studio Code without Microsoft's additions), `kate`, `vim`, `nano` |
| Everything of a set | `sudo tnu-setup app add development` |

`ktrace COMMAND` shows the system calls a program makes, and `gdb` works.
