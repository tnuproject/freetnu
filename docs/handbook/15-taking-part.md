# Building and taking part

## Your own FreeTNU

`maketnu` makes an image from a directory that says what goes in: name,
packages, files, services. It runs on any FreeTNU:

    sudo tpkg install maketnu
    maketnu init mysystem           # a copy of an example, to change
    sudo maketnu build mysystem

The [project page](https://github.com/tnuproject/maketnu) explains the files.

## Building from source

The sources build on Linux and macOS with Rust, LLVM, Python and xorriso:

    git clone --recurse-submodules https://github.com/tnuproject/freetnu
    cd freetnu
    make iso EDITION=minimal

What is where:

| Directory | |
|---|---|
| `kernel` | the kernel, in Rust |
| `kernel/compat` | drivers in C from OpenBSD, NVIDIA and others, in repositories of their own |
| `userland` | every program of the base system |
| `rootfs` | the files of the system as they are |
| `docs/handbook` | this handbook |
| `tests` | programs and scripts that test a running system |

## Testing

    python3 tools/vm.py start build/FreeTNU-VERSION-x86_64-minimal.iso
    python3 tools/vm.py wait "login:" 60
    python3 tools/vm.py login
    python3 tools/vm.py run "uname -a" 10

There are simulated devices for much of the hardware: touchpads, cameras,
Bluetooth, a laptop with its battery. `docs/testing.md` describes them.

## Packages

The recipes are in [universev2](https://github.com/tnuproject/universev2). A
package is a directory with its files and a control file, and `tpkg build
DIRECTORY FILE.tpkg` packs it: see `tpkg(8)`.

## What helps

Reports from real computers, most of all: graphics, Wi-Fi, touchpads, sound,
sleep. Then programs that do not run, pages of the manual that are wrong, and
code. The [roadmap](https://github.com/tnuproject/freetnu/blob/main/ROADMAP.md)
says where this is going.
