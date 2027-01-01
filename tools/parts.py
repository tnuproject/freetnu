#!/usr/bin/env python3
"""FreeTNU's kernel for another system (astraOS): what that takes of it, in one archive.

    make iso EDITION=minimal; cd userland && cargo build ... --bin tnu-btd (the image does that)
    tools/parts.py [VERSION] [OUT.tar.zst]

    kernel            the image the boot loader starts (Limine)
    version           FreeTNU's version and how this build of the kernel is called
    devices           the numbers of the PCI and USB devices it drives (tools/parity/devices.py)
    modules/          drivers that are loaded when their device is there
    firmware/         what the network cards need, under the names their drivers ask for
    tnu-btd           Bluetooth (org.bluez on the system bus)
    licences/         of all that

The kernel finds the two directories by `parts=/where/this/lies` on its command line.
NVIDIA's own driver is not in it: its programs belong to FreeTNU's own packages.
"""
import io, os, subprocess, sys, tarfile, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_rootfs as br

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RELEASE = "x86_64-unknown-none/release"
FIRMWARE = ["bsd-firmware", "iwx-firmware", "wifi-firmware"]
NOT = ("nvidia",)

def packages():
    """(path in the archive, content or what it links to) of the firmware packages and their licences"""
    idx = br.parse_index(open(os.path.join(br.UNIVERSE_OUT, "Packages")).read()); files, links = {}, {}
    for n in FIRMWARE:
        t = tarfile.open(os.path.join(br.UNIVERSE_OUT, idx[n]["Filename"]))
        for m in t:
            p = m.name.removeprefix("files/").removeprefix("usr/")
            if p.startswith("lib/firmware/"): p = "firmware/" + p.removeprefix("lib/firmware/")
            elif p.startswith("share/doc/"): p = "licences/" + p.removeprefix("share/doc/")
            else: continue
            if m.issym(): links[p] = m.linkname
            elif m.isfile(): files[p] = t.extractfile(m).read()
    return files, links

def main():
    version = sys.argv[1] if len(sys.argv) > 1 else os.environ.get("FREETNU_VERSION") or br.VERSION
    out = sys.argv[2] if len(sys.argv) > 2 else f"{ROOT}/build/release/freetnu-{version}-parts.tar.zst"
    get = lambda p: open(f"{ROOT}/{p}", "rb").read()
    files, links = packages()
    kernel = get(f"kernel/target/{RELEASE}/freetnu")
    with tempfile.TemporaryDirectory() as d:
        subprocess.run([sys.executable, f"{ROOT}/tools/parity/devices.py", "--ids", f"{d}/ids"], check=True, stdout=subprocess.DEVNULL); files["devices"] = open(f"{d}/ids", "rb").read()
    import hashlib
    files |= {"kernel": kernel, "version": f"{version}-{hashlib.sha256(kernel).hexdigest()[:8]}\n".encode(), "tnu-btd": get(f"userland/target/{RELEASE}/tnu-btd"), "licences/FreeTNU": get("LICENSE"), "licences/NOTICE.md": get("NOTICE.md")}
    for n in sorted(os.listdir(f"{ROOT}/build/kmods")):
        if (n.endswith(".kmod") or n.startswith("modules.")) and not n.startswith(NOT): files[f"modules/{n}"] = get(f"build/kmods/{n}")
    b = io.BytesIO(); t = tarfile.open(fileobj=b, mode="w", format=tarfile.GNU_FORMAT)
    for p in sorted(files | links):
        i = tarfile.TarInfo(p); i.mode = 0o755 if p == "tnu-btd" else 0o644
        if p in links: i.type, i.linkname = tarfile.SYMTYPE, links[p]; t.addfile(i)
        else: i.size = len(files[p]); t.addfile(i, io.BytesIO(files[p]))
    t.close(); os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    subprocess.run(["zstd", "-19", "-T0", "--long=27", "-q", "-f", "-o", out], input=b.getvalue(), check=True)
    print(f"{out}: {len(files)} files, {len(b.getvalue()) >> 20} MiB, {os.path.getsize(out) >> 20} MiB packed")

if __name__ == "__main__": main()
