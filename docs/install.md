# Installing with sysinstall

`sysinstall` installs FreeTNU on a disk, from the live system of any edition.
It has text menus and can also work alone from a file. The kde-desktop edition
has a graphical installer too; it uses the same engine.

![The summary, before anything is written](screenshots/sysinstall-summary.png)

## Text menus

```sh
sudo sysinstall
```

The pages ask for the system (minimal, server or desktop), language, keyboard,
disk, how it starts (UEFI and BIOS, or UEFI alone), network (automatic or a
fixed address), host name, time zone, your account, root's password (without
one, root is locked), SSH and its keys, what the server should do, firewall and
updates. Arrows move, Tab goes to the buttons, Esc goes back, Ctrl-C asks
whether to leave.

**Nothing is written before the last question.** After the summary the
installer asks once more, and the selected button there is "Back".

It works on the screen, over a serial line and over SSH, from 80x25 up.

## From a file

```sh
sudo sysinstall --list                      # the disks and what is on them
sudo sysinstall --config server.conf --check   # only check the file
sudo sysinstall --config server.conf
```

The file has `key=value` lines. The value is everything after the first `=`,
without quotes. It holds passwords, so it must belong to root with mode 600; a
file under `/run` is deleted after reading.

```ini
disk=/dev/nvme0n1
profile=server
roles=ssh,web
hostname=box.example.org
timezone=Europe/Rome
user=anna
user_password=...
ssh_key=ssh-ed25519 AAAA... anna@laptop
ssh_password=no
```

| Key | Values | Without it |
|---|---|---|
| `disk` | the disk, **erased completely** | required |
| `user` | name of the account | required |
| `user_password`, `fullname` | | none |
| `admin` | `yes`: may use `sudo` | `yes` |
| `root_password` | | root is locked |
| `autologin` | `yes`, `no` (desktops) | `no` |
| `profile` | `keep` (what the medium is), `minimal`, `server`, `desktop` | `keep` |
| `roles` | what a server does, separated by commas | those of the profile |
| `apps` | programs in addition to the desktop's | none |
| `boot` | `both`, `uefi` | `both` |
| `encrypt_password` | the passphrase of the encrypted system (LUKS2), asked for at every start | not encrypted |
| `keymap` | console keyboard, as in `kbdmap` | the current one |
| `xkb_layout`, `xkb_variant`, `xkb_options` | keyboard of desktops | from `keymap` |
| `lang`, `timezone`, `hostname` | | `en_US.UTF-8`, `UTC`, `freetnu` |
| `net` | `dhcp`, `static` | `dhcp` |
| `net_dev`, `net_addr`, `net_gw`, `net_dns` | for `static`; `net_addr` with prefix, `10.0.2.77/24` | |
| `ssh_key` | a public key; may be repeated | none |
| `ssh_password` | `no`: only keys | `yes` |
| `firewall` | `yes`, `no` | `yes` |
| `updates` | `check`, `off` | `check` |
| `gpu_driver`, `dgpu` | see [invidio](https://github.com/tnuproject/invidio) | |
| `repo`, `src` | copy the packages or the source code on the medium | `no` |

A mistake in the file is reported with its line, and the disk stays as it was.
The exit status is 0 when the system is installed, 1 when something failed and
2 for a wrong command line.

If there was no network, packages that are missing are installed at the first
start. See [editions](editions.md) and [servers](servers.md).
