# Introduction

FreeTNU is an operating system for 64-bit PCs. It has a kernel of its own,
written in Rust, and a small base system, also of its own: the first process,
the shell, the usual commands, the package manager, the installer. Around them
runs software you know. The kernel answers the same calls as Linux, so
programs built for Linux run unchanged: KDE Plasma, Firefox, nginx, Python.
Most drivers for network cards and graphics are taken from the BSDs.

This handbook takes you from the download to daily use, on a desktop, a laptop
or a server. It explains how things belong together. For every single command,
file and option there is a page in the manual, on the system with `man NAME`
and on the website under Manual.

## Three editions

There is one FreeTNU, in three images that differ in what is installed already:

| Edition | What is in it | Memory for the live system |
|---|---|---|
| Desktop (`kde-desktop`) | KDE Plasma 6, Firefox, sound, a graphical installer | 4 GB |
| Server (`server`) | OpenSSH, nginx, git, tmux, cron and roles for web, database, files and mail | 2 GB |
| Minimal (`minimal`) | the text console, the package manager, Wi-Fi | 1 GB |

You can turn each into any other later, without installing again:
see [The three editions](08-services.md#change-what-the-system-is).

## What to expect

FreeTNU is young. It is tested in virtual machines on every change and on one
laptop. It is a good system to try, to learn from and to build on. Do not keep
your only copy of anything on it.

What works on which hardware is in [Hardware](11-hardware.md). What is
different from Linux is in [Coming from Linux](14-coming-from-linux.md).

## How this handbook writes things

    sudo tpkg update

is a command to type in a terminal. `sudo` runs it as the administrator and
asks for your password. Words in capitals, such as `NAME`, stand for something
you fill in. `tpkg(8)` names a page of the manual: `man 8 tpkg` shows it.
