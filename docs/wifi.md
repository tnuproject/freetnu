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

`kernel/src/net/wlan/` is modelled on FreeBSD's net80211: a per-interface
VAP with the station state machine (INIT → SCAN → AUTH → ASSOC → handshake →
RUN), active scanning across 2.4 and 5 GHz channels, open-system
authentication, association with an RSN IE, an in-kernel WPA2-PSK supplicant
(PBKDF2 passphrase → PMK, 4-way handshake, group-key handshake, AES key unwrap)
and software CCMP. Drivers are "softmac": they move raw 802.11 frames and tune
channels; the stack turns Ethernet frames into 802.11 data frames (LLC/SNAP)
and back, so IPv4/IPv6, DHCP, SLAAC and sockets work unchanged on `wlan0`.

Supported: open networks, WPA2-Personal (CCMP). Not yet: WPA3-SAE,
WPA2-Enterprise (802.1X/EAP), TKIP-only networks, WEP (deliberately
refused: insecure), 802.11n/ac aggregation and rate control (these
belong in the drivers).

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
      — BSD driver iwx(FreeBSD/OpenBSD), also iwlwifi; native port pending, needs iwx-firmware
```

and listed by `wifi hw` and `/proc/wlandevs`.

### Status: be aware

Recognizing an adapter is not driving it. The chip drivers themselves
(firmware loading, DMA rings, radio calibration: 3,000 to 15,000 lines of C each,
plus binary firmware) are being ported one family at a time, and none is
complete yet. `drivers::wlan::PORTED` lists the ones that are. The planned
order follows how common the hardware is: iwx/iwm (Intel), rtwn/urtwn and run
(USB dongles, which also need USB bulk transfers in the xHCI driver), athn,
bwfm, mwx/mt76, rtw88/rtw89, qwx.

Until your chip is ported, use Ethernet, a USB Ethernet adapter, or a phone in
USB tethering mode.

## Testing without hardware: the `wlansim` radio

Boot the menu entry **"FreeTNU Live (WiFi test radio)"**, or add `wlansim` to
the kernel command line. It attaches `wlan0`, a simulated radio (like Linux's
mac80211_hwsim or FreeBSD's wtap) with two access points:

| SSID | Channel | Security | Network |
|---|---|---|---|
| FreeTNU-WPA2 | 6 | WPA2-PSK/CCMP, passphrase `freetnu-wifi` | 192.168.77.0/24 |
| FreeTNU-Open | 11 | open | 192.168.78.0/24 |

Each AP runs a real WPA2 authenticator (4-way handshake, GTK delivery with AES
key wrap), serves DHCP and answers ARP, ping and UDP echo (port 7):

```
wifi scan
wifi connect FreeTNU-WPA2          # passphrase: freetnu-wifi
ping 192.168.77.1
```

This exercises the whole stack end to end, including the wrong-passphrase path
(the AP logs a bad MIC and `wifi` reports the failure).
