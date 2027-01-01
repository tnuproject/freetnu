#!/usr/bin/env python3
"""How many of the computers' devices does FreeTNU drive, compared with Linux?

    tools/parity/devices.py [--data DIR] [--missing N] [--json FILE]
    tools/parity/devices.py --ids FILE     only the numbers we drive, and by what

Which device is how common comes from the public counts of linux-hardware.org
(github.com/linuxhw: DevicePopulation for PCI, LsUSB for USB), which of them Linux
drives from the same project's list of supported ids. What FreeTNU drives is read
from the sources that are really compiled (the generated file list, the images in
build/kmods) and from the classes that the drivers in Rust take.

The number says "a driver takes this device", not "it was seen to work".
"""
import argparse, json, os, re, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BSD = f'{ROOT}/kernel/compat/bsd'
RAW = 'https://raw.githubusercontent.com/linuxhw/'
FILES = {'pop.md': 'DevicePopulation/HEAD/README.md', 'lsusb.md': 'LsUSB/HEAD/README.md',
         'lpci.md': 'SupportedIDs/HEAD/Linux/pci.ids.md', 'lusb.md': 'SupportedIDs/HEAD/Linux/usb.ids.md'}

# what a user sees as one thing, and the headings that belong to it
PCI = {'Graphics': ['Graphics card'], 'Wi-Fi': ['Net/wireless', 'Net/other'], 'Ethernet': ['Net/ethernet', 'Ethernet controller'],
       'Sound': ['Sound', 'Multimedia controller', 'Multimedia'], 'Disks': ['Storage/ata', 'Storage/ide', 'Storage/nvme', 'Storage/raid', 'Storage/sas', 'Storage/scsi', 'Storage/other'],
       'USB controllers': ['Usb controller'], 'Card readers': ['Sd host controller', 'Card reader', 'Flash memory']}
USB = {'Wi-Fi (USB)': ['Net/wireless', 'Wireless'], 'Ethernet (USB)': ['Net/ethernet'], 'Bluetooth (USB)': ['Bluetooth'], 'Cameras (USB)': ['Camera', 'Webcam', 'Video'],
       'Sound (USB)': ['Audio', 'Sound'], 'Modems (USB)': ['Modem'], 'Card readers (USB)': ['Card reader', 'Disk', 'Cdrom', 'Floppy'],
       'Input (USB)': ['Human interface', 'Input/keyboard', 'Input/mouse', 'Joystick', 'Gamepad', 'Xbox', 'Touchpad', 'Touchscreen'], 'TV sticks (USB)': ['Tv card', 'Dvb card'], 'Serial (USB)': ['Serial controller', 'Converter']}
# TV and capture cards sit under "Multimedia controller" together with sound: only those that are sound count there
CLASSES_PCI = {'Disks': 'ahci, nvme, ide by class', 'USB controllers': 'by class', 'Card readers': 'sdhci by class', 'FireWire': None}
# USB devices that are driven by what they say they are, not by number
BY_KIND = {'Cameras (USB)', 'Sound (USB)', 'Card readers (USB)', 'Input (USB)', 'Bluetooth (USB)'}
# "RAID mode" and VMD: the disks behind them are ordinary ones (ahci.rs, vmd.rs)
RAIDMODE = {f'8086:{x}' for x in '2822 282a 2826 201d 28c0 9a0b 467f 4c3d a77f 7d0b ad0b b06f b07f b60b'.split()}
# sound that is not HD Audio: every one of these needs a driver of its own
OTHER_SOUND = r"AC.?97|ACP|SB Live|Audigy|EMU10|CA0\d|CMI8[37]|ES1\d|ENS|CS46|X-Fi|20K|Xonar|ICE17|VT17|SB0|Sound Blaster|YMF|Maestro|Trident|ALS|SIS7012|Capture|Video|TV|Tuner|Decoder|DVB|CX23|SAA7|Bt87|IPU|Imaging|Camera|Signal Proc"

def data(d):
    os.makedirs(d, exist_ok=True)
    for f, u in FILES.items():
        p = f'{d}/{f}'
        if not os.path.exists(p):
            r = urllib.request.Request(RAW + u, headers={'User-Agent': 'freetnu-parity'})
            open(p, 'wb').write(urllib.request.urlopen(r, timeout=60).read())

def table(path):
    """heading -> [(id, name, count)]"""
    out, now = {}, None
    for l in open(path, encoding='utf-8', errors='replace'):
        if l.startswith('### '): now = re.sub(r' \((PCI|USB)\).*', '', l[4:].strip()); continue
        m = re.match(r'\|\s*(?:pci:|usb:)?([0-9a-f]{4})[-:]([0-9a-f]{4})\s*\|(.*)', l)
        if not m or now is None: continue
        c = [x.strip() for x in m[3].split('|')]
        n = next((int(x) for x in c[::-1] if x.isdigit()), 0)
        out.setdefault(now, []).append((f'{m[1]}:{m[2]}', ' '.join(x for x in c[:3] if x and not x.isdigit() and not re.match(r'^[0-9a-f]{4}:', x)), n))
    return out

# Intel's, VIA's, NVIDIA's, SiS' and ATI's before 2005: AC'97
def old_sound(i): return i in {'8086:2415', '8086:2425', '8086:2445', '8086:2485', '8086:24c5', '8086:24d5', '8086:266e', '8086:25a6', '8086:27de', '8086:7195', '1106:3058', '1106:3059', '10de:01b1', '10de:006a', '10de:00da', '10de:00ea', '10de:0059', '10de:026b', '1002:4341', '1002:4361', '1002:4370', '1002:4382', '1039:7012', '1022:15e2'}

def supported(path): return set(re.findall(r'^\| \[([0-9a-f]{4}:[0-9a-f]{4})\]', open(path, encoding='utf-8', errors='replace').read(), re.M))

def devs(header, kind):
    """OpenBSD's names of numbers: NAME -> 'vvvv:pppp'"""
    v, p = {}, {}
    s = open(header).read()
    for m in re.finditer(rf'#define\s+{kind}_VENDOR_(\w+)\s+0x([0-9a-fA-F]+)', s): v[m[1]] = m[2].lower().zfill(4)
    names = sorted(v, key=len, reverse=True)
    for m in re.finditer(rf'#define\s+{kind}_PRODUCT_(\w+)\s+0x([0-9a-fA-F]+)', s):
        ven = next((n for n in names if m[1].startswith(n + '_')), None)
        if ven: p[m[1]] = f'{v[ven]}:{m[2].lower().zfill(4)}'
    return p

def ours():
    pci, usb = {}, {}
    pd, ud = devs(f'{BSD}/dev/pci/pcidevs.h', 'PCI'), devs(f'{BSD}/dev/usb/usbdevs.h', 'USB')
    files = [l.strip() for l in open(f'{BSD}/freetnu/gen/files.list') if l.strip() and l[0] not in '#-']
    files += [f'freetnu/{f}' for f in os.listdir(f'{BSD}/freetnu') if f.endswith('.c')]
    for f in files:
        if 'quirks' in f or f.endswith(('pci_subr.c', 'usb_subr.c', 'pci_map.c')): continue
        try: s = open(f'{BSD}/{f}', errors='replace').read()
        except OSError: continue
        s = re.sub(r'/\*.*?\*/', '', s, flags=re.S)
        name = os.path.basename(f)[:-2]
        for m in re.finditer(r'\bPCI_PRODUCT_(\w+)', s):
            if m[1] in pd: pci.setdefault(pd[m[1]], name)
        for m in re.finditer(r'\bUSB_PRODUCT_(\w+)', s):
            if m[1] in ud: usb.setdefault(ud[m[1]], name)
        for m in re.finditer(r'\b[A-Z][A-Z0-9_]*\(\s*(\w+)\s*,\s*(\w+)', s):
            k = f'{m[1]}_{m[2]}'
            if k in ud: usb.setdefault(ud[k], name)
            if k in pd: pci.setdefault(pd[k], name)
        for m in re.finditer(r'\{\s*\{?\s*0x([0-9a-f]{4})\s*,\s*0x([0-9a-f]{4})\b', s, re.I): (usb if '/usb/' in f else pci).setdefault(f'{m[1]}:{m[2]}'.lower(), name)
    for f in ('modules.pci', 'modules.net', 'modules.wlan'):
        for l in open(f'{ROOT}/build/kmods/{f}'):
            w = l.split()
            if len(w) == 2: w = ['pci'] + w
            if len(w) >= 3 and re.match(r'^[0-9a-f]{4}:[0-9a-f]{4}$', w[1]): (usb if w[0] == 'usb' else pci)[w[1]] = w[2]
    # the drivers in Rust that go by number
    for f, ven in (('net/iwx/mod.rs', '8086'), ('net/e1000.rs', '8086'), ('sof.rs', '8086'), ('net/r8169.rs', '10ec'), ('net/rtl8139.rs', '10ec')):
        p = f'{ROOT}/kernel/src/drivers/{f}'
        if not os.path.exists(p): continue
        s = open(p).read()
        for t in re.findall(r'ids: &\[([^\]]*)\]', s) + re.findall(r'fn supported\([^{]*\{(.*?)\n\}', s, re.S):
            for x in re.findall(r'0x([0-9A-Fa-f]{4})\b', t): pci.setdefault(f'{ven}:{x.lower()}', os.path.basename(f)[:-3])
    return pci, usb

def main():
    a = argparse.ArgumentParser(); a.add_argument('--data', default=f'{ROOT}/build/parity'); a.add_argument('--missing', type=int, default=0); a.add_argument('--json'); a.add_argument('--only'); a.add_argument('--ids')
    o = a.parse_args()
    if o.ids:
        pci, usb = ours()
        with open(o.ids, 'w') as f: f.write(''.join(f'{b} {i} {d}\n' for b, l in (('pci', pci), ('usb', usb)) for i, d in sorted(l.items())))
        return
    data(o.data)
    pci, usb = ours(); lp, lu = supported(f'{o.data}/lpci.md'), supported(f'{o.data}/lusb.md')
    rows = []
    for kinds, tab, have, linux, bus in ((PCI, table(f'{o.data}/pop.md'), pci, lp, 'pci'), (USB, table(f'{o.data}/lsusb.md'), usb, lu, 'usb')):
        for k, heads in kinds.items():
            if o.only and o.only.lower() not in k.lower(): continue
            v = [x for h in heads for x in tab.get(h, [])]
            total = sum(x[2] for x in v)
            if not total: continue
            byclass = k in ('Disks', 'USB controllers', 'Card readers', 'Sound') if bus == 'pci' else k in BY_KIND
            def we(x):
                if x[0] in have or bus == 'pci' and k == 'Graphics' and x[0][:4] == '10de' and x[0] in linux: return True  # (nouveau asks the chip itself)
                if not byclass: return False
                # a RAID or SAS adapter is no AHCI; a TV card or an audio DSP without a driver is no sound card
                if bus == 'pci' and k == 'Disks': return x[0] in RAIDMODE or x in tab.get('Storage/ata', []) + tab.get('Storage/ide', []) + tab.get('Storage/nvme', [])
                if bus == 'pci' and k == 'Card readers': return x in tab.get('Sd host controller', [])
                if bus == 'pci' and k == 'Sound': return x in tab.get('Sound', []) and not re.search(OTHER_SOUND, x[1], re.I) and not old_sound(x[0])
                return True
            def they(x): return x[0] in linux or we(x)
            w, l = sum(x[2] for x in v if we(x)), sum(x[2] for x in v if they(x))
            miss = sorted((x for x in v if they(x) and not we(x)), key=lambda x: -x[2])
            rows.append((k, total, w, l, miss))
    print(f'{"":22}{"devices":>9} {"FreeTNU":>8} {"Linux":>7} {"of Linux":>9}')
    for k, t, w, l, miss in rows:
        print(f'{k:22}{t:9} {100*w/t:7.1f}% {100*l/t:6.1f}% {100*w/max(l,1):8.1f}%')
        for m in miss[:o.missing]: print(f'      {m[0]}  {m[2]:6}  {m[1][:70]}')
    if o.json: json.dump([{'kind': k, 'devices': t, 'freetnu': w, 'linux': l} for k, t, w, l, _ in rows], open(o.json, 'w'), indent=1)
if __name__ == '__main__': main()
