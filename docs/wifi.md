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
and software CCMP. Drivers move raw 802.11 frames; "softmac" ones (wlsim) also let
the stack hop channels, firmware-driven ones (iwx) implement the `hw_scan`,
`join_bss` and `assoc_done` hooks of `WlanDriver` instead; the stack turns Ethernet frames into 802.11 data frames (LLC/SNAP)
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
      — BSD driver iwx(FreeBSD/OpenBSD), also iwlwifi
iwx: Intel Wi-Fi 6 AX200 (8086:2723, hw rev 0x340, rf 0x10a100), firmware iwx-cc-a0-77
```

and listed by `wifi hw` and `/proc/wlandevs`.

## Native drivers

`drivers::wlan::PORTED` lists the chip families that have a native driver;
every other recognized adapter is reported but not driven.

### iwx: Intel Wi-Fi 6 / 6E

`kernel/src/drivers/net/iwx/` is a port of OpenBSD's `iwx(4)`
(if_iwx.c, ISC licence). It drives:

| Adapter | PCI IDs | Firmware |
|---|---|---|
| Wi-Fi 6 AX200 | 8086:2723 | `iwx-cc-a0-77` |
| Wi-Fi 6 AX201, 9560/9461/9462 CNVi on Qu/QuZ platforms | 8086:02f0, 06f0, a0f0, 34f0, 3df0, 4df0, 43f0 | `iwx-Qu*-{hr,jf}-b0-77` (picked from the silicon and RF revisions) |
| Wi-Fi 6E AX210 | 8086:2725 | `iwx-ty-a0-gf-a0-77` + `.pnvm` |
| Wi-Fi 6E AX211 / AX411 / Killer 1675-1690 | 8086:2726, 51f0, 51f1, 54f0, 7a70, 7af0, 7f70 | `iwx-so-a0-gf-a0-77` (`gf4` for Killer) + `.pnvm` |

Meteor Lake adapters (8086:7e40) need the newer MLD firmware interface and are
not supported yet.

The firmware comes preinstalled (package `iwx-firmware`, on the ISO and on
installed systems, kept up to date by OTA). If it was removed, install it again
over a wired Ethernet connection:

```bash
sudo tpkg install iwx-firmware
```

The package installs Intel's redistributable images (linux-firmware tag
20241210, SHA-256 pinned) as `/lib/firmware/iwx/iwx-*`. The driver notices
them within a few seconds, starts the firmware and `wlan0` is ready: `wifi
scan`, `wifi connect <ssid>`. No reboot needed.

What the driver does: PCIe bring-up and power gating, firmware loading through
the context-info DMA interface (gen2 for AX200/AX201, gen3 with image loader
and platform NVM for AX210/AX211), the command queue, the RX ring, the
management/data TX queue, NVM and regulatory (LAR) channel list,
firmware-driven 2.4/5 GHz scanning (UMAC scan), PHY/MAC/binding/station
contexts, session protection during association, power and multicast setup,
firmware rate control (legacy OFDM/CCK rates). WPA2 runs in FreeTNU's stack
(software CCMP), so the firmware never sees keys. A firmware crash or rfkill
restarts the adapter and the stack reconnects by itself.

Not yet: 802.11n/ac/ax rates and aggregation (throughput is limited to
legacy rates, up to 54 Mbit/s), 6 GHz channels, hardware crypto, power
saving, MSI-X interrupts (the driver is polled from the 1 kHz timer).

**Testing status:** the driver compiles against layouts generated from
OpenBSD's headers (`tools/iwxgen/iwxgen.py`), the firmware files and command
versions were checked offline, and the shared 802.11 path is tested end to end
with `wlansim`. It has **not yet run on real Intel hardware**: there is no
emulator for these chips. If it fails on your machine, `dmesg | grep iwx`
shows the step that failed; please open an issue with that output and
`lspci -nn`. Boot with `iwx=off` to disable the driver.

### Others

The remaining families (3,000 to 15,000 lines of C each, plus firmware) are
ported one at a time; the planned order follows how common the hardware is:
iwm (older Intel), rtwn/urtwn and run (USB dongles, which also need USB bulk
transfers in the xHCI driver), athn, bwfm, mwx/mt76, rtw88/rtw89, qwx.

Until your chip is ported, use wired Ethernet (USB network adapters and phone
tethering need USB bulk transfers, not supported yet).

Right after boot the driver loads the firmware from disk; `wifi status` and
`wifi scan` wait for it (a few seconds). `dmesg | grep -i firmware` shows the
files the kernel loaded, `dmesg | grep -i iwx` how the adapter started.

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

## Intel adapters start on first use

The iwx driver recognizes the adapter at boot but brings it up (loads the
firmware into it) only at the first `wifi` command, or at boot when a network
is saved in `/etc/wlan.conf`. A problem during bring-up can therefore not
stop the machine from booting. If the machine still hangs at boot, the boot
menu entry "no Intel Wi-Fi driver" (`iwx=off debug`) turns the driver off and
keeps the kernel log on screen. While the adapter is not ready, the kernel
log (`dmesg | grep iwx`) gets a line every 30 s saying why.
