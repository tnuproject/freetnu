# Editions, installers and drivers: the interface contract

One installation engine (`sysinstall`), two front ends (its own text UI,
Calamares on the desktop), one tool that turns any FreeTNU system into a
desktop or a server (`tnu-setup`). This file is the contract between them.

## Principles

* **Nothing destructive before everything needed is known to work.** Missing
  packages, unreadable boot files, invalid settings: all checked before the
  first write to the disk.
* **Secrets never appear in argv, logs or world-readable files.** Installers
  pass a 0600 configuration file under /run and delete it when done.
* **Data, not code.** Profiles, roles and applications are files in
  /usr/share/freetnu; tools/build_rootfs.py and the installed tools read the
  same files.
* **Honest hardware support.** What cannot work on FreeTNU is shown with the
  reason and cannot be selected.
* Everything can be re-run (idempotent) and works offline as far as possible.

## 1. Data files (rootfs/usr/share/freetnu/)

`profiles/{minimal,server,desktop}.profile`, `roles/NAME.role` (server roles),
`apps/NAME.app` (desktop applications). `key=value` lines, `#` comments:

    name=Web server (nginx)
    description=Serves static sites and proxies applications
    packages=nginx certbot certbot-nginx      # space separated
    services=nginx                            # bootd units to enable
    ports=80/tcp 443/tcp                      # opened in the firewall
    default=no                                # preselected in installers
    base=yes                                  # apps only: preinstalled on the desktop ISO
    size=12                                   # MiB downloaded, approximate
    order=10                                  # position in menus

A profile adds: `variant_id=` and `variant=` (os-release), `sysctl=` lines
(repeatable, `sysctl=kernel.profile=server`).

## 2. Files on a configured system

    /etc/freetnu/profile        PROFILE=server|desktop|minimal
                                ROLES=web database      APPS=libreoffice ...
    /etc/sysctl.conf            key=value or key = value, applied at boot
    /etc/sysctl.d/*.conf        the same, in lexical order, before sysctl.conf
    /etc/tnufw.conf             firewall rules (section 5)
    /etc/network.conf           static network (existing format)
    /etc/freetnu/firstboot      pending work: lines `profile NAME`, `role NAME`,
                                `app NAME`, `pkg NAME`, `mirror`, `src`; each line is
                                removed when it is done. Log: /var/log/firstboot.log.
                                Replaces /etc/firstboot-fetch (still read).
    /etc/invidio.conf           driver=ID, dgpu=on|off, brightness=N%

## 3. tnu-setup (userland/src/bin/tnu-setup.rs)

    tnu-setup                       text UI: choose profile, roles or apps
    tnu-setup status
    tnu-setup list [profiles|roles|apps] [--tsv]
    tnu-setup desktop [--apps a,b] [-y]
    tnu-setup server  [--roles a,b] [-y]
    tnu-setup minimal [-y]          stops and disables what a profile enabled
                                    (packages stay unless --purge)
    tnu-setup role add|remove NAME [-y]
    tnu-setup app  add|remove NAME [-y]
    tnu-setup firstboot             run by bootd: performs /etc/freetnu/firstboot

`--tsv`: `id<TAB>name<TAB>description<TAB>default(yes|no)<TAB>installed(yes|no)<TAB>size<TAB>packages`.
Exit status 0 ok, 1 failure, 2 usage. Shared code: `userland/src/setup.rs`
(`tnu::setup`): parsing of the data files, state file, applying a selection.

## 4. sysinstall configuration (`sysinstall --config FILE [--progress] [--check]`)

`key=value`, one per line, `#` comments; unknown keys are errors.
`--check` validates only. `--progress` prints `@progress PCT MESSAGE` lines on
stdout; failure prints `@error MESSAGE` and exits 1. FILE must be owned by root
and not accessible by others. A line is split at its first `=` and the rest is the
value, unchanged: no trimming, quotes or trailing comments (passwords contain
all of these). `xkb_variant`, `xkb_options`, `root_password`, `encrypt_password` and `apps`
may be empty. Names are validated before the disk is touched. sysinstall reads FILE,
deletes it when it is below /run, and ignores SIGPIPE under `--progress`: a
front end that dies must not leave a half-written disk or a password behind.
stdout may be a regular file: flush after every line.

    disk=/dev/sda               required (or `preview`)
    place=disk                  disk, free, free:MIB, /dev/sda3 or shrink:/dev/sda3:80G
    boot=both|uefi              default both
    encrypt_password=...        root partition on LUKS2, opened with this; empty: not
    keymap=it                   console keymap (tnu::kbd)
    xkb_layout=it  xkb_variant= desktop keyboard; comma lists for more than one
                                layout (`us,ru` and `,phonetic`)
    xkb_options=                e.g. grp:alt_shift_toggle, the switch between
                                them (SDDM, lock screen and KWin)
    lang=it_IT.UTF-8
    timezone=Europe/Rome
    hostname=box
    user=anna  fullname=Anna    user_password=...  admin=yes|no
    root_password=...           empty: root login locked, administration with sudo
    autologin=yes|no            desktop only
    profile=keep|minimal|server|desktop
    roles=web,database          apps=libreoffice,thunderbird
    net=dhcp|static  net_dev=em0  net_addr=192.168.1.10/24  net_gw=192.168.1.1
    net_dns=1.1.1.1,9.9.9.9
    ssh_key=ssh-ed25519 AAAA... repeatable; goes to the user's authorized_keys
    ssh_password=yes|no         sshd PasswordAuthentication
    firewall=yes|no
    updates=check|off
    gpu_driver=ID               from `invidio drivers --tsv`
    dgpu=on|off
    repo=yes|no  src=yes|no     the distribution sets

`sysinstall --list --tsv`: `dev bytes sector kind model usable(yes|no) reason parts serial place least`.
With `--places` the lines after a disk are the places beside what is on it: `place` is the value for the
configuration (`shrink:/dev/sda3` still needs `:SIZE`), `bytes` what is there or can be had, `least` what
FreeTNU needs. For the disk itself `place` is empty.
(tab separated; `parts`: comma separated list of what is on the disk now;
`serial`: `-` when unknown). An unchanged disk always gives the same line: the
graphical installer lists again just before it starts and stops if it differs.

The installed system keeps neither `/etc/freetnu/live` nor the `calamares`
package (or at least not its two .desktop files).

## 5. Kernel (kernel/src)

* `/proc/sys/kernel/profile` (rw, root): `balanced` (default), `desktop`,
  `server`; also `profile=` on the boot command line. It sets the scheduler time
  slice and wake-up preemption and the write-back thresholds.
  Individually: `/proc/sys/kernel/sched_timeslice_ms`,
  `/proc/sys/vm/dirty_background_bytes`, `/proc/sys/net/core/somaxconn`.
* `/proc/net/filter` (rw, root): host packet filter. A write replaces the
  whole rule set atomically or fails with EINVAL leaving the old one. Lines:

      default in accept|drop
      allow|deny in tcp|udp|icmp|any [PORT[-PORT]] [from CIDR] [on IFACE]

  First match wins, then the default. Always accepted: loopback, packets of
  existing connections (TCP; UDP replies to what this host sent), ICMP errors
  and ICMPv6 neighbour discovery, DHCP client replies. Reading returns the
  rules in the same syntax followed by `# packets=N` counters.
* `tnufw` (netutils multi-call or own binary): `status`, `enable`, `disable`,
  `allow PORT[/PROTO] [from CIDR]`, `deny ...`, `delete ...`, `default drop|accept`,
  `reload`. It keeps /etc/tnufw.conf: `enabled=yes|no` and the rule lines above.
* `sysctl` (coreutils): `sysctl [-a] [-w] key[=value] | -p [FILE] | --system`.

## 6. invidio

    invidio drivers [--tsv]
    invidio setup --driver ID [--dgpu on|off] [--root DIR] [--no-packages] [-y]

TSV: `pci<TAB>vendor<TAB>gpu name<TAB>driver id<TAB>title<TAB>state<TAB>packages<TAB>reason`,
state is `recommended`, `available` or `unsupported`. `unsupported` drivers can
never be set up (exit 1 with the reason). One line per GPU and driver, the
recommended one first; a machine without a display controller has one line with
pci `-` and vendor `none` (software rendering works there too). There is one
`driver=` for the whole machine: installers offer the choices of the GPU that
drives the display (the first line of the table when nothing else is known).

    invidio check [--root DIR]      exit 1 if the configured driver is not usable
    --proc-file FILE                simulate a machine (samples: invidio/tests/proc);
                                    setup accepts it with --dry-run or --root only

A kernel driver becomes selectable when its name is on the `drivers:` line of
/proc/driver/gpu and invidio's registry (drivers.d) has an entry for it.

## 7. Calamares (universev2/recipes/calamares)

Built from the upstream release in an Arch Linux container by GitHub Actions
(no Python, no KPMcore). View modules: welcome, locale, keyboard, `tnudisk`,
`tnugpu`, `tnuapps`, users, summary, finished; job module `tnuinstall` writes the
section 4 file and runs `sysinstall --config FILE --progress`.
