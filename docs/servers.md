# Servers on FreeTNU

The **server** edition (`FreeTNU-<version>-x86_64-server.iso`) is the minimal
system plus OpenSSH (sshd starts at boot), nginx (installed, not started),
rsync, tmux, htop, git, nano, cron (cronie), logrotate, bind-tools, jq, ncdu,
iperf3, sqlite, openssl and wget. Any edition can install the same packages
from universev2.

The quickest way to a working server is `sudo tnu-setup server --roles ...`: see
[editions.md](editions.md). The rest of this page is about single packages.

## Services

Daemons are bootd units in `/etc/bootd/services`. Every server package in
universev2 brings one (named `65-<service>.service`) together with a start
script in `/usr/libexec/freetnu/svc/<service>` that keeps the daemon in the
foreground. Units of installed packages are **disabled** until you enable them:

```bash
sudo tpkg install nginx
sudo bootctl enable --now nginx   # now and at every boot (/etc/bootd/enabled/nginx)
bootctl status nginx
bootctl list
```

`bootctl enable/disable` is remembered across reboots; a unit installed after
boot is picked up the first time `bootctl` names it. Logs go to
`/var/log/bootd/<unit>.log` (`bootctl logs nginx -f`). The install scripts create the daemon's system
user (uids from 130; `sshd` is 22 and `postgres` 70, as on Alpine).

| Package | Service | Notes |
|---|---|---|
| `nginx` | `nginx` | serves `/var/www/localhost/htdocs` (a welcome page) |
| `apache2` | `apache2` | `/etc/apache2/httpd.conf`; `php83-apache2` for mod_php |
| `lighttpd`, `caddy`, `haproxy` | same name | |
| `php83-fpm` | `php-fpm83` | FastCGI on 127.0.0.1:9000 |
| `openssh-server` | `sshd` | host keys are generated at the first start |
| `mariadb` | `mariadb` | the data directory is created at the first start |
| `postgresql17` | `postgresql` | `initdb` at the first start, runs as `postgres` |
| `redis`, `memcached` | same name | |
| `dnsmasq`, `unbound` | same name | |
| `vsftpd`, `samba-server` (`smbd`), `mosquitto`, `squid` | | |
| `cronie` | `crond` | |
| `prometheus-node-exporter` | `node-exporter` | |

Certificates: `certbot`, `certbot-nginx`, `certbot-apache`.

## Firewall and kernel settings

```bash
sudo tnufw allow ssh; sudo tnufw allow http; sudo tnufw enable
echo 'kernel.profile = server' | sudo tee /etc/sysctl.d/10-profile.conf
```

See [firewall.md](firewall.md) and [kernel-profiles.md](kernel-profiles.md).

## Limits

- File locks (`fcntl`, `flock`) are always granted: they do not keep two
  processes apart. Do not let several programs write to one SQLite database or
  start a database server twice on the same data.
- The firewall is `tnufw` ([firewall.md](firewall.md)). `iptables`, `nftables`
  and `fail2ban` are not in the repository: the kernel has no netfilter.
- Daemons run under one big kernel lock: fine for home and small servers, not
  for heavy multi-core loads.
- `lsusb` prints `unable to initialize usb spec` (libudev-zero has no hardware
  database) and shows IDs without vendor names.
