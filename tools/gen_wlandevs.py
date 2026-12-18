#!/usr/bin/env python3
"""Build FreeTNU's wireless device database from the BSD kernels' sources.

usage: tools/gen_wlandevs.py <dir with freebsd/ openbsd/ netbsd/ checkouts>

It reads the match tables of every 802.11 driver of OpenBSD, NetBSD and
FreeBSD (native net80211 drivers and FreeBSD's LinuxKPI ports: iwlwifi,
rtw88, rtw89, mt76, ath10k/11k/12k), resolves symbolic IDs through each
system's pcidevs/usbdevs, and writes:

  kernel/src/drivers/wlan/ids.rs   compact tables the kernel matches at boot
  rootfs/usr/share/misc/wlandevs   one line per device, read by `wifi hw`

Only device IDs and names are extracted (facts, not code); the driver code
itself is not copied.
"""
import os, re, sys
from collections import defaultdict

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# driver -> (description, firmware needed, family)
DRIVERS = {
    "iwm":     ("Intel Wireless 7260/3160/3165/3168/7265/8260/8265/9260/9560 (802.11ac)", "iwm-firmware", "intel"),
    "iwx":     ("Intel Wi-Fi 6/6E AX200/AX201/AX210/AX211 and 9560 (802.11ax)", "iwx-firmware", "intel"),
    "iwn":     ("Intel WiFi Link 4965/5x00/6x00/100/1000/2x00/130 (802.11n)", "iwn-firmware", "intel"),
    "wpi":     ("Intel PRO/Wireless 3945ABG", "wpi-firmware", "intel"),
    "ipw":     ("Intel PRO/Wireless 2100", "ipw-firmware", "intel"),
    "iwi":     ("Intel PRO/Wireless 2200BG/2225BG/2915ABG", "iwi-firmware", "intel"),
    "iwlwifi": ("Intel Wi-Fi (all generations up to Wi-Fi 7 BE200, FreeBSD LinuxKPI)", "iwlwifi-firmware", "intel"),
    "ath":     ("Atheros AR5210/AR5211/AR5212/AR5413/AR5416/AR9xxx (802.11a/b/g/n)", "", "atheros"),
    "athn":    ("Atheros AR9xxx 802.11n (AR5008/AR9280/AR9285/AR9287/AR9271/AR7010)", "athn-firmware (USB)", "atheros"),
    "ath10k":  ("Qualcomm Atheros QCA988x/QCA6174/QCA9377/QCA99x0 (802.11ac, FreeBSD LinuxKPI)", "ath10k-firmware", "qualcomm"),
    "ath11k":  ("Qualcomm QCA6390/WCN6855/QCN9074 (802.11ax, FreeBSD LinuxKPI)", "ath11k-firmware", "qualcomm"),
    "ath12k":  ("Qualcomm WCN7850/QCN9274 (802.11be, FreeBSD LinuxKPI)", "ath12k-firmware", "qualcomm"),
    "qwx":     ("Qualcomm QCA6390/WCN6855 802.11ax (OpenBSD)", "qwx-firmware", "qualcomm"),
    "qwz":     ("Qualcomm WCN7850 802.11be (OpenBSD)", "qwz-firmware", "qualcomm"),
    "bwfm":    ("Broadcom/Cypress FullMAC BCM43xx (PCIe, USB, SDIO)", "bwfm-firmware (brcmfmac)", "broadcom"),
    "bwi":     ("Broadcom AirForce BCM4301/4306/4309/4318 (softmac)", "bwi-firmware", "broadcom"),
    "bwn":     ("Broadcom BCM43xx softmac (FreeBSD)", "bwn-firmware", "broadcom"),
    "malo":    ("Marvell Libertas 88W8335/88W8310", "malo-firmware", "marvell"),
    "mwl":     ("Marvell 88W8363 802.11n (FreeBSD)", "mwl-firmware", "marvell"),
    "mwx":     ("MediaTek MT7921/MT7922 802.11ax (OpenBSD)", "mwx-firmware", "mediatek"),
    "mt76":    ("MediaTek MT76x0/MT7615/MT7663/MT7915/MT7921/MT7922/MT7925/MT7996 (FreeBSD LinuxKPI)", "mt76-firmware", "mediatek"),
    "mtw":     ("MediaTek MT7601U USB", "mtw-firmware", "mediatek"),
    "ral":     ("Ralink RT2560/RT2561/RT2661/RT2860/RT3090/RT3290/RT3592/RT5390", "ral-firmware", "ralink"),
    "ural":    ("Ralink RT2500USB", "", "ralink"),
    "rum":     ("Ralink RT2501USB/RT2601USB", "rum-firmware", "ralink"),
    "run":     ("Ralink/MediaTek RT2700/RT2800/RT3000/RT3500/RT3900/RT5300/RT5500 USB", "run-firmware", "ralink"),
    "rtwn":    ("Realtek RTL8188CE/RTL8192CE/RTL8188EE (PCI) and RTL8188CU/EU/FU/8192CU/EU/8812AU/8821AU (USB, FreeBSD)", "rtwn-firmware", "realtek"),
    "urtwn":   ("Realtek RTL8188CU/RTL8188EU/RTL8188RU/RTL8192CU/RTL8192EU USB", "urtwn-firmware", "realtek"),
    "rsu":     ("Realtek RTL8188SU/RTL8191SU/RTL8192SU USB", "rsu-firmware", "realtek"),
    "urtw":    ("Realtek RTL8187L/RTL8187B USB", "", "realtek"),
    "rtw":     ("Realtek RTL8180L/RTL8185 (802.11b/g)", "", "realtek"),
    "rtw88":   ("Realtek RTL8822BE/CE, RTL8821CE, RTL8723DE, RTL8814AE and USB/SDIO variants (FreeBSD LinuxKPI)", "rtw88-firmware", "realtek"),
    "rtw89":   ("Realtek RTL8852AE/BE/CE, RTL8851BE, RTL8922AE (802.11ax/be, FreeBSD LinuxKPI)", "rtw89-firmware", "realtek"),
    "otus":    ("Atheros AR9170 USB 802.11n", "otus-firmware", "atheros"),
    "uath":    ("Atheros AR5005UG/AR5005UX USB (AR5523)", "uath-firmware", "atheros"),
    "atu":     ("Atmel AT76C50x USB", "", "atmel"),
    "upgt":    ("Conexant/Intersil Prism GT USB", "upgt-firmware", "intersil"),
    "pgt":     ("Conexant/Intersil Prism GT/Duette/Indigo (PCI, CardBus)", "pgt-firmware", "intersil"),
    "zyd":     ("ZyDAS ZD1211/ZD1211B USB", "", "zydas"),
    "acx":     ("Texas Instruments ACX100/ACX111", "acx-firmware", "ti"),
    "atw":     ("ADMtek ADM8211", "", "admtek"),
    "an":      ("Aironet 4500/4800/340/350", "", "aironet"),
    "wi":      ("Lucent Hermes / Intersil Prism2/2.5/3 / Symbol Spectrum24", "", "hermes"),
}

def numeric(s):
    s = s.strip().strip("()")
    try: return int(s, 0)
    except ValueError: return None

def parse_devs(path, kind):
    """pcidevs/usbdevs: vendor NAME 0xID desc / product VENDOR NAME 0xID desc"""
    vendors, products, vname = {}, {}, {}
    if not os.path.exists(path): return vendors, products, vname
    for line in open(path, encoding="latin-1"):
        f = line.split(None, 3)
        if len(f) >= 3 and f[0] == "vendor":
            v = numeric(f[2])
            if v is not None:
                vendors[f[1]] = v; vname[f[1]] = (f[3].strip() if len(f) > 3 else f[1])
        elif len(f) >= 3 and f[0] == "product":
            g = line.split(None, 4)
            if len(g) >= 4:
                p = numeric(g[3])
                if p is not None: products[g[1] + "_" + g[2]] = (p, g[4].strip() if len(g) > 4 else g[2])
    return vendors, products, vname

PAIR = re.compile(r"\b(PCI|USB)_VENDOR_(\w+)\s*,\s*(?:PCI|USB)_PRODUCT_(\w+)")
DEFINE = re.compile(r"#\s*define\s+(\w+)\s*\(\s*(\w+)\s*,\s*(\w+)[^)]*\)(.*)")

def read(p):
    try: return open(p, encoding="latin-1").read()
    except OSError: return ""

def driver_of(fname):
    n = os.path.basename(fname)
    n = re.sub(r"^if_", "", n); n = re.sub(r"\.c$", "", n)
    n = re.sub(r"_(pci|usb|cardbus|sdio)$", "", n)
    return {"ral_usb": "ural"}.get(n, n)

def bsd_native(osname, base, entries):
    pv, pp, pvn = parse_devs(f"{base}/sys/dev/pci/pcidevs", "pci")
    uv, up, uvn = parse_devs(f"{base}/sys/dev/usb/usbdevs", "usb")
    for sub in ("pci", "usb", "cardbus", "sdmmc"):
        d = f"{base}/sys/dev/{sub}"
        if not os.path.isdir(d): continue
        for fn in sorted(os.listdir(d)):
            if not (fn.startswith("if_") and fn.endswith(".c")): continue
            src = read(f"{d}/{fn}")
            if "net80211/ieee80211_var.h" not in src: continue
            drv = driver_of(fn)
            if osname == "openbsd" and fn == "if_ral.c": drv = "ural"
            if osname == "freebsd" and fn == "if_ral.c": drv = "ural"
            bus = "usb" if sub == "usb" else "sdio" if sub == "sdmmc" else "pci"
            add_pairs(osname, drv, bus, src, pv, pp, pvn, uv, up, uvn, entries)
    # FreeBSD keeps most drivers in their own directories
    if osname == "freebsd":
        for drv in ("iwm", "iwn", "iwx", "wpi", "ipw", "iwi", "malo", "mwl", "bwi", "bwn", "ral", "otus", "rtwn", "ath"):
            d = f"{base}/sys/dev/{drv}"
            if not os.path.isdir(d): continue
            for dp, _, fs in os.walk(d):
                for fn in fs:
                    if not fn.endswith((".c", ".h")): continue
                    src = read(os.path.join(dp, fn))
                    bus = "usb" if "/usb" in dp or "usb" in fn else "pci"
                    add_pairs(osname, drv, bus, src, pv, pp, pvn, uv, up, uvn, entries)
                    add_hex_tables(osname, drv, bus, src, entries)
        d = f"{base}/sys/dev/usb/wlan"
        if os.path.isdir(d):
            for fn in os.listdir(d):
                if fn.startswith("if_") and fn.endswith(".c"):
                    add_pairs(osname, driver_of(fn), "usb", read(f"{d}/{fn}"), pv, pp, pvn, uv, up, uvn, entries)

def add_pairs(osname, drv, bus, src, pv, pp, pvn, uv, up, uvn, entries):
    vt, pt, vn = (uv, up, uvn) if bus == "usb" else (pv, pp, pvn)
    found = [(v, p) for (_, v, p) in PAIR.findall(src)]
    # helper macros such as URTWN_DEV(v, p) -> USB_VENDOR_##v, USB_PRODUCT_##v##_##p
    for m in DEFINE.finditer(src.replace("\\\n", " ")):
        name, a, b, body = m.groups()
        if f"_VENDOR_##{a}" in body and f"_PRODUCT_##{a}##_##{b}" in body:
            for c in re.finditer(r"\b%s\(\s*(\w+)\s*,\s*(\w+)" % re.escape(name), src):
                found.append((c.group(1), c.group(1) + "_" + c.group(2)))
    for v, p in found:
        if v not in vt or p not in pt: continue
        vid, (pid, desc) = vt[v], pt[p]
        entries[(bus, vid, pid)][drv].add(osname)
        entries[(bus, vid, pid)]["@desc"] = entries[(bus, vid, pid)].get("@desc") or f"{vn.get(v, v)} {desc}"

def add_hex_tables(osname, drv, bus, src, entries):
    # FreeBSD Intel drivers: { 0x8086, 0x095a, ... } or PCI_PRODUCT defines local to the driver
    if drv == "mwl":
        for m in re.finditer(r"\{\s*0x11ab\s*,\s*(0x[0-9a-fA-F]{4})", src):
            entries[("pci", 0x11ab, int(m.group(1), 16))][drv].add(osname)
    if drv == "ath" and "_DEV_ATH_DEVID_H_" in src:
        for m in re.finditer(r"#define\s+(\w+_DEVID\w*)\s+(0x[0-9a-fA-F]{4})\b", src):
            if "VENDOR" in m.group(1): continue
            k = ("pci", 0x168c, int(m.group(2), 16))
            entries[k][drv].add(osname); entries[k].setdefault("@desc", "Atheros " + m.group(1).replace("_DEVID", "").replace("_", " "))
    if drv in ("iwm", "iwn", "iwx", "wpi", "ipw", "iwi"):
        for m in re.finditer(r"#define\s+(?:PCI_PRODUCT_INTEL_\w+|IWX?M?_PCI_\w+|\w+_DEVICE_\w+)\s+(0x[0-9a-fA-F]{4})\b", src):
            key = ("pci", 0x8086, int(m.group(1), 16))
            entries[key][drv].add(osname)
        for m in re.finditer(r"\{\s*0x8086\s*,\s*(0x[0-9a-fA-F]{4})", src):
            entries[("pci", 0x8086, int(m.group(1), 16))][drv].add(osname)

LKPI_VENDORS = {"PCI_VENDOR_ID_REALTEK": 0x10ec, "PCI_VENDOR_ID_MEDIATEK": 0x14c3, "PCI_VENDOR_ID_QCOM": 0x17cb,
                "PCI_VENDOR_ID_ATHEROS": 0x168c, "PCI_VENDOR_ID_INTEL": 0x8086, "PCI_VENDOR_ID_AMD": 0x1022,
                "ATHEROS": 0x168c, "QCOM": 0x17cb, "MEDIATEK": 0x14c3, "REALTEK": 0x10ec,
                "RTW_USB_VENDOR_ID_REALTEK": 0x0bda, "RTW_USB_VENDOR_ID_EDIMAX": 0x7392}

def linuxkpi(base, entries):
    c = f"{base}/sys/contrib/dev"
    if not os.path.isdir(c): return
    for top, drv in (("iwlwifi", "iwlwifi"), ("rtw88", "rtw88"), ("rtw89", "rtw89"), ("mediatek/mt76", "mt76"),
                     ("athk/ath10k", "ath10k"), ("athk/ath11k", "ath11k"), ("athk/ath12k", "ath12k")):
        d = f"{c}/{top}"
        if not os.path.isdir(d): continue
        defs, srcs = {}, []
        for dp, _, fs in os.walk(d):
            for fn in fs:
                if fn.endswith((".c", ".h")):
                    s = read(os.path.join(dp, fn)); srcs.append((dp, fn, s))
                    for m in re.finditer(r"#define\s+(\w+)\s+\(?\s*(0x[0-9a-fA-F]+)\s*\)?", s): defs[m.group(1)] = int(m.group(2), 16)
        def val(x):
            x = x.strip()
            if x in LKPI_VENDORS: return LKPI_VENDORS[x]
            if x in defs: return defs[x]
            try: return int(x, 0)
            except ValueError: return None
        for dp, fn, s in srcs:
            chip = re.sub(r"\.c$", "", fn)
            for m in re.finditer(r"IWL_PCI_DEVICE\(\s*(0x[0-9a-fA-F]+)", s):
                k = ("pci", 0x8086, int(m.group(1), 16)); entries[k][drv].add("freebsd")
            for m in re.finditer(r"\bPCI_DEVICE\(\s*(\w+)\s*,\s*(\w+)\s*\)", s):
                v, p = val(m.group(1)), val(m.group(2))
                if v and p is not None:
                    k = ("pci", v, p); entries[k][drv].add("freebsd"); entries[k].setdefault("@desc", f"{chip}")
            for m in re.finditer(r"\bPCI_VDEVICE\(\s*(\w+)\s*,\s*(\w+)\s*\)", s):
                v, p = val(m.group(1)), val(m.group(2))
                if v and p is not None:
                    k = ("pci", v, p); entries[k][drv].add("freebsd"); entries[k].setdefault("@desc", f"{chip}")
            for m in re.finditer(r"\bUSB_DEVICE(?:_AND_INTERFACE_INFO|_INTERFACE_CLASS)?\(\s*(\w+)\s*,\s*(\w+)", s):
                v, p = val(m.group(1)), val(m.group(2))
                if v and p is not None:
                    k = ("usb", v, p); entries[k][drv].add("freebsd"); entries[k].setdefault("@desc", f"{chip}")

def main():
    if len(sys.argv) < 2: print(__doc__); return 2
    src = sys.argv[1]
    entries = defaultdict(lambda: defaultdict(set))
    for osname in ("openbsd", "netbsd", "freebsd"):
        if os.path.isdir(f"{src}/{osname}"): bsd_native(osname, f"{src}/{osname}", entries)
    linuxkpi(f"{src}/freebsd", entries)
    names = sorted(DRIVERS)
    idx = {n: i for i, n in enumerate(names)}
    rows = []
    for (bus, v, p), m in sorted(entries.items()):
        desc = m.get("@desc", "")
        for drv, oses in sorted((k, x) for k, x in m.items() if not k.startswith("@")):
            if drv not in idx: continue
            rows.append((bus, v, p, drv, sorted(oses), desc))
    os.makedirs(f"{ROOT}/kernel/src/drivers/wlan", exist_ok=True)
    with open(f"{ROOT}/kernel/src/drivers/wlan/ids.rs", "w") as o:
        o.write("// @generated by tools/gen_wlandevs.py from the OpenBSD, NetBSD and FreeBSD\n")
        o.write("// driver match tables. Do not edit by hand.\n\n")
        o.write("/// (name, description, firmware package, vendor family)\n")
        o.write("pub static DRIVERS: &[(&str, &str, &str, &str)] = &[\n")
        for n in names: d, fw, fam = DRIVERS[n]; o.write(f"    ({n!r}, {d!r}, {fw!r}, {fam!r}),\n".replace("'", '"'))
        o.write("];\n\n/// OS bits: 1 = FreeBSD, 2 = OpenBSD, 4 = NetBSD\n")
        bits = lambda oses: sum({"freebsd": 1, "openbsd": 2, "netbsd": 4}[x] for x in oses)
        for bus in ("pci", "usb", "sdio"):
            sel = [r for r in rows if r[0] == bus]
            o.write(f"/// (vendor, device, driver index, OS bits)\npub static {bus.upper()}: &[(u16, u16, u8, u8)] = &[\n")
            for _, v, p, drv, oses, _ in sel: o.write(f"    (0x{v:04x}, 0x{p:04x}, {idx[drv]}, {bits(oses)}),\n")
            o.write("];\n\n")
    os.makedirs(f"{ROOT}/rootfs/usr/share/misc", exist_ok=True)
    with open(f"{ROOT}/rootfs/usr/share/misc/wlandevs", "w") as o:
        o.write("# FreeTNU wireless device database (generated by tools/gen_wlandevs.py)\n")
        o.write("# bus vendor:device driver systems description\n")
        for bus, v, p, drv, oses, desc in rows:
            o.write(f"{bus}\t{v:04x}:{p:04x}\t{drv}\t{','.join(oses)}\t{desc}\n")
    per = defaultdict(int)
    for r in rows: per[r[3]] += 1
    print(f"{len(rows)} device entries, {len(per)} drivers:", " ".join(f"{k}={per[k]}" for k in sorted(per)))
    missing = [n for n in names if n not in per]
    if missing: print("drivers without IDs found:", " ".join(missing))
    return 0

if __name__ == "__main__":
    sys.exit(main())
