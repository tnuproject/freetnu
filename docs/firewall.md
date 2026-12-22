# Firewall

FreeTNU has a stateful host firewall: a packet filter in the kernel
(`/proc/net/filter`) and the tool `tnufw` that keeps its configuration in
`/etc/tnufw.conf`. It filters what arrives **for this machine**, IPv4 and IPv6
alike. It is off until you enable it.

## Quick start

```bash
sudo tnufw allow ssh
sudo tnufw allow http
sudo tnufw allow https
sudo tnufw allow 5432/tcp from 192.168.1.0/24
sudo tnufw enable              # now and at every boot
sudo tnufw status
```

After `enable`, everything that is not allowed is dropped without an answer.

| Command | Effect |
|---|---|
| `tnufw status` | the active rules and how many packets each one matched |
| `tnufw enable`, `disable` | switch it on or off, now and at boot; the rules are kept |
| `tnufw allow WHAT [from ADDR[/BITS]] [on IFACE]` | let new traffic in |
| `tnufw deny WHAT [from …] [on …]` | drop it |
| `tnufw delete [allow\|deny] WHAT …` | remove a rule |
| `tnufw default drop\|accept` | what happens to everything else |
| `tnufw reload` | load the file again after editing it |

`WHAT` is a port (`443`: TCP and UDP), a range (`8000-8100`), a name from
`/etc/services`, each optionally with `/tcp` or `/udp`; or `tcp`, `udp`,
`icmp`, `any`. Without `WHAT` the rule is about everything, so a ban is
`tnufw deny from 192.0.2.7`.

The first rule that matches decides. `tnufw` therefore puts a new rule in
front of wider rules that say the opposite: the ban above works although
`allow ssh` was there first.

## You cannot lock yourself out by accident

- `tnufw enable` during an SSH session adds a rule that keeps that session's
  port open, and says so. On the console it only warns when sshd is running and
  its port is about to be closed.
- `allow`, `deny`, `delete`, `default` and `disable` refuse a change after which
  the current SSH session could not connect again. `--force` does it anyway.
- `tnufw reload` trusts the file you edited, but warns.
- Connections that exist already are never cut by a rule change.

## What always passes

- loopback;
- packets of existing TCP connections, and everything this machine starts itself;
- UDP from an address and port this machine sent to in the last 3 minutes
  (DNS, NTP …);
- answers to our pings, and ICMP errors: path MTU discovery needs them;
- IPv6 neighbour discovery and multicast listener discovery;
- DHCP answers.

Pings *to* this machine are new traffic: `tnufw allow icmp` answers them while
the default is drop.

Fragments are put together before the rules see them, so a port cannot hide in
a later fragment. Programs with an `AF_PACKET` socket (tcpdump, the DHCP client)
see packets before the filter, as on Linux.

## The file

`/etc/tnufw.conf` holds `enabled=yes|no` and the rules; comments and the order
of the lines survive `tnufw`:

```
enabled=yes
default in drop
allow in tcp 22
allow in tcp 80
allow in tcp 443
# office
allow in tcp 5432 from 192.168.1.0/24
allow in icmp
deny in any on wlan0
```

`tnufw` writes a complete new file, has the kernel accept the rules, and only
then replaces the old file.

The unit `07-firewall` loads the rules at boot, before any network service
starts. If the file cannot be understood, the machine is neither left open nor
unreachable: only SSH is let in, the unit is marked as failed, and
`bootctl status firewall` shows the line that is wrong. Repair it and run
`tnufw reload`.

## The kernel interface

`/proc/net/filter` (root only) can be read and written:

```
default in accept|drop
allow|deny in tcp|udp|icmp|any [PORT[-PORT]] [from CIDR] [on IFACE]
```

One `write(2)` is one complete rule set. It replaces the old one in one step;
if anything in it is wrong the write fails with `EINVAL`, the old set stays and
`dmesg` names the line. A set has at most 1024 rules. Use `tnufw` for large sets:
`cat` and shell redirection may split a long text into several writes, and each
of them would be a set of its own.

Reading gives the rules in the same syntax with `# packets=N` after each; the
last line counts replies and packets of existing connections. Replacing the
rules resets the counters.

A rule set costs nothing for established traffic, which is looked up directly;
only the first packet of a flow walks the list.

## Limits

- Incoming traffic only: no filtering of outgoing traffic, no forwarding rules,
  no NAT, no rate limits per address, no logging of single packets.
- Packets are dropped, never rejected with an answer.
- There is no netfilter: `iptables`, `nftables` and `fail2ban` do not work.

## Floods

These work with and without the filter:

- Half-open connections are bounded per listening socket, by the backlog of
  `listen(2)`. Beyond that the kernel answers with SYN cookies and
  remembers nothing, so real clients still get in.
- `net.core.somaxconn` (4096) limits the backlog a program can ask for.
- Connections in TIME_WAIT keep only a small record, at most 32768 of them.
- Fragments waiting for the rest, neighbour tables and ICMP errors are bounded.

Tests: `tests/qemu/net_test.py firewall lan tcp server`, `tests/net_units.rs`.
