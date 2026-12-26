# WiFi on FreeTNU

## The `wifi` tool

`wifi` manages wireless connections from the shell (`wlanctl` is the same
program, kept for scripts).

| Command | What it does |
|---|---|
| `wifi` / `wifi status` | interface, network, signal, security, IPv4 address |
| `wifi scan` | networks in range, strongest first, with signal bars, channel, security, `saved`/`connected` tags |
| `wifi connect <ssid> [passphrase]` | joins the network, asks for the passphrase (hidden) if it is protected, runs DHCP, saves it |
| `wifi connect <ssid> <pass> --no-save` | same, without saving |
| `wifi disconnect` | leaves the network and drops its address |
| `wifi saved` / `wifi forget <ssid>` | saved networks |
| `wifi auto` | joins the strongest saved network in range |
| `wifi auto on` / `wifi auto off` | enables/disables autoconnect at boot |
| `wifi menu` | interactive picker (numbered list, hidden networks, rescan) |
| `wifi radio on` / `off` | switches the radio |
| `wifi hw` | wireless hardware found, its BSD driver, firmware and status |
| `wifi hw <vendor:device>` | looks up any PCI/USB ID in the BSD driver database |
| `-i <dev>` | selects the interface (default: the first `wlan*`) |

Saved networks live in `/etc/wlan.conf` (mode 0600, root only):

```
network<TAB>My Home WiFi<TAB>my passphrase
autoconnect off        # optional
```

At boot, `/etc/bootd/scripts/network.sh` runs `wifi auto -q` and then
`dhclient`, so a saved network comes up by itself.

## The 802.11 stack

Scanning, association, WPA2 and WPA3, encryption, 802.11n/ac/ax rates and aggregation are OpenBSD's net80211(9), and so are the drivers below it: both are compiled into the kernel from OpenBSD's sources
(`kernel/compat/bsd`, unchanged but for blocks marked `__FreeTNU__`). What
OpenBSD's `ifconfig join` does is in `compat/bsd/freetnu/if_wlan.c`, for the
`wifi` command and the desktop's network manager. Frames enter and leave
FreeTNU's own network stack as Ethernet frames, so IPv4/IPv6, DHCP, SLAAC and
sockets work on `wlan0` as on a cable. Every wireless interface is `wlanN`.

Supported: open networks, WPA2-Personal and WPA3-Personal (CCMP), with
protected management frames. Not yet: networks of companies and universities
that ask for a user name (802.1X/EAP), OWE. Refused: WEP, and WPA1/TKIP.

### WPA3

WPA3 proves to both sides that the other one knows the passphrase without
sending anything that could be used to guess it (SAE). It is used by itself
wherever the access point offers it, also in networks that have WPA2 as well.

- The arithmetic on the curve P-256 is in `kernel/src/net/wlan/sae.rs` and in
  OpenBSD's `net80211/ieee80211_sae.c`. The first takes the same time for every
  passphrase, and is checked against the examples of IEEE 802.11 before its
  first use.
- Both ways to the password element are there: hash to element, and hunting
  and pecking for access points older than about 2020, which OpenBSD leaves out.
- Management frames are protected, so nobody can throw a computer out of the
  network with a forged frame.
- If SAE comes to nothing twice (not because of the passphrase) in a network
  that also has WPA2, WPA2 is used.

It needs a driver that can protect management frames: Intel from Wi-Fi 5 on
(`iwm`, `iwx`) and Qualcomm's Wi-Fi 6 and 7 (`qwx`). With the others,
`/proc/net/wlan` says `wpa3: not with this driver`; they join networks in
WPA2/WPA3 mode with WPA2.

## Hardware: the BSD driver database

`tools/gen_wlandevs.py` reads the match tables of **every** wireless driver in
FreeBSD, OpenBSD and NetBSD, including FreeBSD's LinuxKPI ports, and generates:

- `kernel/src/drivers/wlan/ids.rs`: the kernel matches PCI devices at boot
  and USB devices as the xHCI driver enumerates them;
- `/usr/share/misc/wlandevs`: the text database behind `wifi hw`.

The current database has **1462 device IDs across 42 driver families**:
acx, an, ath, ath10k, ath11k, ath12k, athn, atu, atw, bwfm, bwi, ipw, iwi,
iwlwifi, iwm, iwn, iwx, malo, mt76, mtw, mwl, mwx, otus, pgt, qwx, qwz, ral,
rsu, rtw, rtw88, rtw89, rtwn, rum, run, uath, upgt, ural, urtw, urtwn, wi, wpi,
zyd (bwn's IDs live in FreeBSD's bhnd tables; its chips are covered by bwi).

Every recognized adapter is reported at boot, for example:

```
wlan: pci 8086:2723 at 02:00.0: Intel Wi-Fi 6/6E AX200/AX201/AX210/AX211 and 9560 (802.11ax)
      — BSD driver iwx(FreeBSD/OpenBSD), also iwlwifi
iwx: Intel Wi-Fi 6 AX200 (8086:2723, hw rev 0x340, rf 0x10a100), firmware iwx-cc-a0-77
```

and listed by `wifi hw` and `/proc/wlandevs`.

## Native drivers

All of OpenBSD's wireless drivers, PCI and USB (`drivers::wlan::PORTED`):

| Maker | Drivers | Chips |
|---|---|---|
| Intel | ipw iwi wpi iwn iwm iwx | from PRO/Wireless 2100 to Wi-Fi 7 cards in Wi-Fi 6E mode: 3945, 4965, 5000, 6000, 7260, 8265, 9560, AX200, AX201, AX210, AX211 |
| Realtek | rtw rtwn urtw urtwn rsu | RTL8180, 8185, 8187; 8188CE, 8192CE, 8188EE, 8723AE; USB 8188CU/EU, 8192CU/EU, 8188SU, 8192SU |
| Qualcomm/Atheros | ath athn otus uath qwx qwz | AR5xxx, AR9xxx, AR9271; Wi-Fi 6 QCA6390, WCN6855; Wi-Fi 7 WCN7850 |
| MediaTek/Ralink | ral ural rum run mtw mwx | RT2500 to RT5390, MT7601U, MT7921, MT7922, MT7925 |
| Broadcom | bwi bwfm | BCM43xx AirForce, FullMAC PCIe and USB |
| Others | malo acx pgt upgt atw atu wi an zyd | Marvell 88W8335, TI, Prism, ADMtek, Atmel, WaveLAN, Aironet, ZyDAS |

Recognized but without a driver, because OpenBSD has none: Realtek
RTL8821CE, 8822BE/CE, 8723DE, 8852AE/BE/CE, 8922AE (FreeBSD's rtw88 and
rtw89), Qualcomm Atheros QCA6174, QCA9377, QCA988x (ath10k), Marvell's Wi-Fi 5
and MediaTek MT7615/MT7663. `wifi hw` says so.

### Firmware

Most chips need firmware, in `/lib/firmware`. Three packages have it, and all
three are in every edition:

| Package | For |
|---|---|
| `iwx-firmware` | Intel Wi-Fi 6 and 6E |
| `wifi-firmware` | the other Intel cards, MediaTek, Broadcom, Qualcomm (from linux-firmware, fixed by SHA-256) |
| `bsd-firmware` | Ralink, Realtek, and Ethernet cards that need some (built from OpenBSD's sources) |

ipw, iwi, malo, acx, pgt, upgt, atu, bwi and Apple's
Broadcom cards need files whose licence does not allow us to ship them, or
that we do not have: `dmesg | grep firmware` names the file, which goes in
`/lib/firmware`.

### What has been tested

The whole path (scan, WPA2, WPA3, a wrong passphrase, DHCP, traffic with aggregated
frames) runs in every test build on a simulated radio below OpenBSD's
net80211. **No real wireless card has run these drivers on FreeTNU yet.** If
yours does not work, please open an issue with `dmesg` and `lspci -nn`; the
kernel options for finding out more:

- `wlandebug`: every state change of net80211 in `dmesg`;
- `iwx=rust`: the older driver of our own for Intel Wi-Fi 6 (54 Mbit/s at most);
- `iwx=off`: no driver for Intel Wi-Fi 6 (the boot menu has an entry for it).

## USB network adapters and phones

The same way, all of OpenBSD's: ASIX AX88172/178/179 (axe, axen), Realtek
RTL8150, 8152, 8153, 8156 (url, ure), Aquantia (uaq), SMSC and Microchip
(smsc, mue), Moschip (mos), Davicom (udav), ADMtek (aue), CATC (cue), Kawasaki
(kue), and by class CDC Ethernet, NCM and RNDIS (cdce, uncm, urndis): most
phones sharing their connection by USB. An adapter may be plugged in at any
time: it gets an address by itself (`dhclient -w`, the network service).

## Testing without hardware: the `wlansim` radio

Boot the menu entry **"FreeTNU Live (WiFi test radio)"**, or add `wlansim` to
the kernel command line. It attaches `wlan0`, a simulated radio (like Linux's
mac80211_hwsim) with a small driver of its own below OpenBSD's net80211, and
four access points:

| SSID | Channel | Security | Network |
|---|---|---|---|
| FreeTNU-WPA2 | 6 | WPA2-PSK/CCMP, passphrase `freetnu-wifi` | 192.168.77.0/24 |
| FreeTNU-Open | 11 | open | 192.168.78.0/24 |
| FreeTNU-WPA3 | 1 | WPA3 only, same passphrase: hash to element, asks for a token first, sends forged deauthentications | 192.168.79.0/24 |
| FreeTNU-Mixed | 3 | WPA2 and WPA3 (hunting and pecking), same passphrase | 192.168.80.0/24 |

Each AP has the other half of SAE and of the 4-way handshake, which shares no
code with OpenBSD's, serves DHCP and answers ARP, ping and UDP echo (port 7):

```
wifi scan
wifi connect FreeTNU-WPA2          # passphrase: freetnu-wifi
ping 192.168.77.1
```

This exercises the whole stack end to end, including the wrong-passphrase path
(the AP logs a bad MIC and `wifi` reports the failure).
`tests/qemu/wifi.txt` does all of it. `wlansim=rust` puts our own older station
(`kernel/src/net/wlan`) in the place of OpenBSD's.
