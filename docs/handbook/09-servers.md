# Servers

    sudo tnu-setup server --roles ssh,web

makes any FreeTNU a server, and the server edition asks for the roles during
installation. A role installs its packages, configures and starts them, and
opens the ports in the firewall if that is on.

| Role | What | Ports |
|---|---|---|
| `ssh` | OpenSSH | 22 |
| `web` | nginx and certbot | 80, 443 |
| `web-apache` | Apache and certbot, in place of `web` | 80, 443 |
| `php` | PHP, connected to the web server | |
| `database` | MariaDB | |
| `postgresql` | PostgreSQL | |
| `cache` | Redis | |
| `files` | shared folders for Windows, macOS and Linux (Samba) | 445 |
| `dns` | a name server for the local network (Unbound) | 53 |
| `proxy` | HAProxy | 8080 |
| `backup` | a backup every night with restic | |
| `monitoring` | numbers for Prometheus | 9100 |

    sudo tnu-setup role add database php
    sudo tnu-setup role remove php

## A web server in five minutes

    sudo tnu-setup server --roles ssh,web
    sudo tnufw enable
    echo '<h1>Hello</h1>' | sudo tee /var/www/localhost/htdocs/index.html

The configuration is in `/etc/nginx`; `sudo bootctl reload nginx` reads it
again. A certificate, once the name of the server points to it:

    sudo certbot --nginx -d www.example.org

## Before it is on the internet

1. Log in with keys. Put your public key into `~/.ssh/authorized_keys`, then
   `PasswordAuthentication no` into `/etc/ssh/sshd_config`, and restart `sshd`.
2. Turn the firewall on, with nothing allowed that is not needed.
3. Set `kernel.profile = server` in `/etc/sysctl.d/10-profile.conf` if the
   edition did not do it. It lets work go on longer before the next task gets
   its turn.
4. Keep it up to date, and have a backup elsewhere.
5. Read `security(7)`: it says what FreeTNU protects, and what it does not.

## What to know

All kernel code runs under one lock. That is fine at home and for small
servers, and slower than Linux on machines with many processors and much
traffic.

## Containers

```
sudo tpkg install podman
sudo podman run --rm docker.io/library/debian:stable-slim echo hello
```

Podman takes the images that Docker does, and most of its commands. It works
without `sudo` too: each user has containers of their own, which cannot do more
than the user can.

```
podman run -d -p 8080:80 docker.io/library/nginx
podman ps
podman build -t mine .
```

`--memory`, `--cpus`, `--pids-limit` and `--device-write-bps` limit a container,
the administrator's and everybody else's. What files it keeps in memory counts
too, and goes first when it has too much.

Docker works as well, for the administrator:

```
sudo tpkg install docker
sudo bootctl enable docker
sudo docker run --rm debian:stable-slim echo hello
```

The rules of `nftables` and `iptables` are those of
Linux; the ones you add last until the next start. The firewall of
FreeTNU itself is [`tnufw`](06-networking.md).
