# Server profile: the administration tools; what the server does is in the roles (format: docs/design/editions-contract.md, section 1)
name=Server
description=Administration tools, scheduled jobs and log rotation; the roles decide what it serves
variant_id=server
variant=Server
packages=rsync tmux htop git nano cronie logrotate gzip bind-tools jq ncdu iperf3 sqlite openssl wget
services=crond
sysctl=kernel.profile=server
sysctl=net.core.somaxconn=4096
order=20
size=20
