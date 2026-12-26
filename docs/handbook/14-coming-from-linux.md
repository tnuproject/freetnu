# Coming from Linux

Your programs, your dotfiles and most of your habits work as they are. This
chapter is about the rest.

## The same thing under another name

| Linux | FreeTNU |
|---|---|
| `apt`, `dnf`, `pacman` | `tpkg` |
| `apt full-upgrade` to a new release | `tnu-update apply` |
| `systemctl` | `bootctl` |
| `journalctl -u NAME` | `bootctl logs NAME` |
| units in `/etc/systemd/system` | `/etc/bootd/services` |
| `nmcli`, `iwctl` | `wifi` (`nmcli` works too) |
| `ufw` | `tnufw` |
| `timeshift`, `snapper` | `tnusnap` |
| `ubuntu-drivers`, `nvidia-settings` | `invidio` |
| `strace` | `ktrace` |
| `sosreport`, `inxi` | `tnu-report`, `fetch` |
| `/etc/default/grub` | `limine.conf` on the EFI partition |
| WSL, distrobox | `tuxjail` |

## What is different

**The kernel and the base system are one thing.** They are made together,
tested together and updated together, as in the BSDs. Packages come on top.

**An update can be undone.** Every update of the system keeps the old one, with
its kernel, and `tnu-update rollback` returns to it.

**The shell** is `tsh`, small and quick to start. It covers the POSIX shell and
some of bash, not all of it. `sudo tpkg install bash` and `chsh` give you the
one you are used to.

**Network cards** are called after their driver (`em0`, `re0`), Wi-Fi is
`wlan0`.

**The base commands** know the common options, not every one of GNU.
`man NAME` says which.

**There is no systemd**, no udev daemon, and no PolicyKit or logind of the
usual kind. Small programs of our own answer in their place, so desktops do not
notice.

## What is missing

- Kubernetes and Docker without root have not been tried ([Podman and Docker](09-servers.md) work);
- modules for the Linux kernel: VirtualBox as host, ZFS, DKMS;
- KVM: FreeTNU runs in virtual machines, not as their host;
- eBPF beyond filters for sockets and control groups, and perf;
- the system itself on LVM (on LUKS it can be), and LVM's mirrors, snapshots
  and thin volumes;
- printers.

The [list of known limitations](https://github.com/tnuproject/freetnu#status-and-known-limitations)
is kept up to date.

## Why it can still be worth it

- **Memory-safe where it counts.** Kernel, first process, shell, package
  manager and network tools are written in Rust.
- **You can read it.** The kernel without its drivers is about fifty thousand lines.
- **One small base.** The minimal edition starts in seconds and needs about
  as much memory as a browser tab.
- **Everything is signed**: packages, their index, updates.
- **It is yours to change.** `maketnu` builds a system of your own, with your
  packages and files, into an image that starts and installs.
