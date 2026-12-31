# Minimal, server, desktop: what a system is set up as

There is one FreeTNU. The three ISO editions differ only in what is installed
on top of the base system, and `tnu-setup` turns any of them into any other,
on the running system, without reinstalling.

| Profile | What it adds |
|---|---|
| `minimal` | nothing: text console, `tpkg`, Wi-Fi, installer |
| `server` | administration tools, scheduled jobs, log rotation, and the **roles** you choose |
| `desktop` | KDE Plasma on Wayland, SDDM and the **applications** you choose |

```bash
sudo tnu-setup                          # menus
sudo tnu-setup server --roles ssh,web   # the same without questions: add -y
sudo tnu-setup desktop --apps mpv
sudo tnu-setup minimal                  # text console again
tnu-setup status                        # what this system is now
tnu-setup list                          # everything there is to choose
```

On [64-bit ARM](arm64.md) there are `minimal` and `server`; `desktop` says which
packages it misses and changes nothing.

In the menus, Space ticks an entry, Enter confirms, Esc goes back. A summary
with the download size follows, and nothing changes before you accept it.

## What happens

1. The choice is checked: unknown names, roles that exclude each other,
   packages missing from the repository, free disk space, the network.
2. All packages are downloaded. If that fails nothing has been changed, and the
   files already downloaded are kept: run the same command again to go on.
3. The packages are installed, services started, and the choice is written to
   `/etc/freetnu/profile`, `/etc/os-release` (`VARIANT`) and
   `/etc/sysctl.d/10-profile.conf`.

Running a command twice is harmless. On a live system the changes are in memory
and lost at power-off.

Going to `minimal`, or removing a role, stops and disables services but keeps
the packages, and always keeps the data. Add `--purge` to remove the packages.
Packages you installed yourself with `tpkg` are never removed.

## Server roles

| Role | What | Ports |
|---|---|---|
| `ssh` | OpenSSH; preselected | 22 |
| `web` | nginx, certbot | 80, 443 |
| `web-apache` | Apache, certbot; not together with `web` | 80, 443 |
| `php` | PHP-FPM, connected to nginx or Apache | |
| `database` | MariaDB, on the local socket | |
| `postgresql` | PostgreSQL 17, local | |
| `cache` | Valkey (the free Redis), local | |
| `files` | Samba: home directories and `/srv/share` | 445 |
| `dns` | Unbound, for the local network | 53 |
| `proxy` | HAProxy | 8080 |
| `backup` | restic every night, BorgBackup | |
| `monitoring` | Prometheus node exporter | 9100 |

`tnu-setup list roles --tsv` prints the current list for scripts. The first
start creates what a service needs (host keys, data directories, passwords in
files only root can read), and a hint says what to do next.

```bash
sudo tnu-setup role add database php
sudo tnu-setup role remove php --purge
```

If the firewall (`tnufw`) is installed, the ports of a role are opened with it
and closed when it is removed.

A role or application whose packages are not in the repository yet is listed as
not available and cannot be chosen.

## Applications

The desktop comes with the applications marked `base=yes` in
`/usr/share/freetnu/apps`. Others are added and removed by name:

```bash
sudo tnu-setup app add prismlauncher
sudo tnu-setup app remove kcalc
```

## After the installation

What the installer could not do without a network is listed in
`/etc/freetnu/firstboot`, one line for each thing (`profile desktop`,
`role web`, `app mpv`, `pkg tmux`). At boot the `firstboot` service waits for
the network, does them one by one and removes each line when it is done. If a
download breaks or the computer is switched off, it goes on later or at the
next boot. While it works, a line on the login screen says so:

    * Setting up this system: Server (1 of 4): waiting for the network

The details are in `/var/log/firstboot.log`.

## Services

```bash
bootctl list
bootctl status nginx
sudo bootctl enable --now nginx     # at every boot, and now
sudo bootctl reload nginx           # read the configuration again
bootctl logs nginx -n 50            # -f follows
sudo bootctl reset-failed nginx     # after "giving up": forget the failures
```

A command on a service that does not exist, or that fails to start, says so and
ends with a non-zero status. A service that ignores the request to stop is
killed after `TimeoutStop` seconds. What services print goes to
`/var/log/bootd/NAME.log`, rotated by size.

To change a unit from a package without editing it, put the keys in
`/etc/bootd/override/NAME`, for example `TimeoutStop=60`. The keys are
`TimeoutStart`, `TimeoutStop`, `StopSignal`, `ReloadSignal` and `LogMax`, next
to those of the unit itself.

## Changing the sets

Profiles, roles and applications are text files in
`rootfs/usr/share/freetnu/{profiles,roles,apps}`; the ISO build and `tnu-setup`
read the same ones. The format is in
[the contract](design/editions-contract.md), section 1. In addition:

- `hint=` is shown after the setup, `conflicts=` names roles that exclude this one;
- `base=yes` in a role: its packages are on the server ISO already;
- `NAME.setup` next to a role is run with `add` before its services start and
  with `remove` after they stop.

`tools/check_editions.py` checks the files against the repository and CachyOS'
index and lists the packages still to be ported; `--fix-sizes` updates `size=`.
