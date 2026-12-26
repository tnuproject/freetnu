# Networking

## Cable

A network card gets its address by itself (DHCP, and SLAAC for IPv6), also when
the cable or a USB adapter is plugged in later.

    ip addr             # the addresses
    ip route            # the way out
    ping example.org

Cards are named after their driver, as in the BSDs: `em0`, `re0`, `vtnet0`.

## Wi-Fi

On the desktop, click on the network in the panel. In a terminal:

| Command | |
|---|---|
| `wifi scan` | networks in range |
| `sudo wifi connect "NAME"` | join; asks for the password and saves it |
| `wifi` | the present connection |
| `sudo wifi forget "NAME"` | delete a saved one |
| `wifi hw` | which card, which driver, and what is wrong |

Open networks and those with a password work, with WPA2 and with WPA3 (which
some cards cannot do yet: `wifi` says so). Networks of companies and
universities that ask for a user name (802.1X) do not work yet.

Phones that share their connection over USB work like a network card.

## A fixed address

Write `/etc/network.conf`:

    static em0 192.168.1.10/24 192.168.1.1
    dns 192.168.1.1
    dhcp no

The first line has the card, the address with its prefix, and the router.
`dhcp no` keeps other cards from asking for an address. Then:

    sudo bootctl restart network

The name of the computer is in `/etc/hostname`, names of others in `/etc/hosts`.

## Firewall

The firewall filters what arrives at this computer. It is off on the desktop
until you turn it on, and on after an installation of the server edition.

    sudo tnufw allow ssh
    sudo tnufw allow 5432/tcp from 192.168.1.0/24
    sudo tnufw enable
    sudo tnufw status

After `enable`, everything that is not allowed is dropped. Answers to your own
connections always pass. `tnufw` keeps an SSH session you are working in from
locking itself out. More in `tnufw(8)`.

## From one computer to another

    ssh anna@server             # needs: tpkg install openssh
    scp report.pdf anna@server:
    rsync -a photos/ anna@server:photos/

To let others in: `sudo tnu-setup role add ssh`. For shared folders in a local
network see the role `files` in [Servers](09-servers.md).

## Bluetooth

On the desktop, use the Bluetooth symbol in the panel. In a terminal:

    bluetooth scan
    bluetooth pair "NAME OF THE DEVICE"

Keyboards, mice and headphones work. Sending files and the microphone of a
headset do not yet.
