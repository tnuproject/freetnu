#!/bin/tsh
# Bring up networking: IPv6 configures itself (SLAAC); IPv4 via DHCP.
# Static configuration: create /etc/network.conf with lines like
#   static em0 192.168.1.10/24 192.168.1.1
#   dns 1.1.1.1
if [ -f /etc/network.conf ]; then
  grep '^static ' /etc/network.conf | while read kw dev addr gw; do
    ifconfig $dev $addr up
    [ -n "$gw" ] && route add default gw $gw dev $dev
  done
  grep '^dns ' /etc/network.conf | while read kw ns; do echo "nameserver $ns" >> /etc/resolv.conf; done
  grep -q '^dhcp no' /etc/network.conf && exit 0
fi
[ -f /etc/wlan.conf ] && wlanctl auto > /dev/null
exec /sbin/dhclient -q
