#!/bin/tsh
# Bring up networking: IPv6 configures itself (SLAAC); IPv4 via DHCP.
# Static configuration: create /etc/network.conf with lines like
#   static em0 192.168.1.10/24 192.168.1.1
#   dns 1.1.1.1
#   dhcp no             (nothing but the lines above: no DHCP, no Wi-Fi)
# Interfaces without a `static` line still use DHCP; `dns` lines win over the
# servers a DHCP server announces.
if [ -f /etc/network.conf ]; then
  grep '^static ' /etc/network.conf | while read kw dev addr gw; do
    ifconfig $dev $addr up
    [ -n "$gw" ] && route add default gw $gw dev $dev
  done
  # written anew: the file is on the disk, appending would repeat the lines at every boot
  if grep -q '^dns ' /etc/network.conf; then
    echo "# from /etc/network.conf" > /etc/resolv.conf
    grep '^dns ' /etc/network.conf | while read kw ns; do echo "nameserver $ns" >> /etc/resolv.conf; done
  fi
  # dhclient sets the clock when it gets an address; without it, do it here
  grep -q '^static ' /etc/network.conf && timesync -q &
  grep -q '^dhcp no' /etc/network.conf && exit 0
fi
# (in the background: a cable does not wait for the radio)
[ -f /etc/wlan.conf ] && wifi auto -q &
# stays: cables and adapters that are plugged in later
exec /sbin/dhclient -w
