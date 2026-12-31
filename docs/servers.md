# Servers on FreeTNU

The **server** edition (`FreeTNU-<version>-x86_64-server.iso`) is the minimal
system plus OpenSSH (sshd starts at boot), nginx (installed, not started),
rsync, tmux, htop, git, nano, cron (cronie), logrotate, bind-tools, jq, ncdu,
iperf3, sqlite, openssl and wget. Any edition can install the same packages
from universev2.

The quickest way to a working server is `sudo tnu-setup server --roles ...`: see
[editions.md](editions.md). The rest of this page is about single packages.

## Services

The server packages are those of CachyOS and Arch Linux and bring their own
systemd units (`/usr/lib/systemd/system`). bootd reads them and starts the
daemon as they say: user, directories, limits, `Type=notify`. FreeTNU's own
services are in `/etc/bootd/services`. Services of installed packages are
**disabled** until you enable them:

```bash
sudo tpkg install nginx
sudo bootctl enable --now nginx   # now and at every boot (/etc/bootd/enabled/nginx)
bootctl status nginx
bootctl list
```

`bootctl enable/disable` is remembered across reboots; a unit installed after
boot is picked up the first time `bootctl` names it. Logs go to
`/var/log/bootd/<unit>.log` (`bootctl logs nginx -f`). The system users of the
daemons come from the packages' `sysusers.d` files. `systemctl enable --now
nginx` does the same as `bootctl`.

| Package | Service | Notes |
|---|---|---|
| `nginx` | `nginx` | with the role "web" it serves `/var/www/localhost/htdocs` (a welcome page) |
| `apache` | `httpd` | `/etc/httpd/conf/httpd.conf`; `php-apache` for mod_php |
| `lighttpd`, `caddy`, `haproxy` | same name | |
| `php-fpm` | `php-fpm` | socket `/run/php-fpm/php-fpm.sock` |
| `openssh` | `sshd` | host keys are generated at the first start |
| `mariadb` | `mariadb` | the data directory is created at the first start |
| `postgresql` | `postgresql` | `initdb` at the first start, runs as `postgres` |
| `valkey` | `valkey` | takes the place of Redis |
| `memcached`, `dnsmasq`, `unbound` | same name | |
| `vsftpd`, `mosquitto`, `squid` | same name | |
| `samba` | `smb` | |
| `cronie` | `cronie` | |
| `prometheus-node-exporter` | same name | |

The names used until FreeTNU 0.7 (`apache2`, `php83-fpm`, `postgresql17`,
`redis`, `openssh-server`...) still work with `tpkg install`, and the services
that were enabled stay so when a system is updated.

Certificates: `certbot`, `certbot-nginx`, `certbot-apache`.

## Firewall and kernel settings

```bash
sudo tnufw allow ssh; sudo tnufw allow http; sudo tnufw enable
echo 'kernel.profile = server' | sudo tee /etc/sysctl.d/10-profile.conf
```

See [firewall.md](firewall.md) and [kernel-profiles.md](kernel-profiles.md).

## Limits

- The firewall is `tnufw` ([firewall.md](firewall.md)). `iptables`, `nftables`
  and `fail2ban` are not in the repository: the kernel has no netfilter.
- Only the most frequent system calls run on several processors at the same
  time; the others take turns under one kernel lock. Fine for home and small
  servers, not for heavy multi-core loads.
- `lsusb` prints `unable to initialize usb spec` (libudev-zero has no hardware
  database) and shows IDs without vendor names.
