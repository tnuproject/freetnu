#!/usr/bin/env python3
"""Build the release artifacts after `make iso`: the OTA bundle and its signed
channel manifest, plus a versioned copy of the ISO.

    FREETNU_VERSION=0.2.0 python3 tools/mkota.py [--channel stable] [--notes TEXT] [--require-signature]

Output in build/release/:
    FreeTNU-<ver>-x86_64-<edition>.iso  live/installer ISOs (minimal, server, kde-desktop)
    freetnu-<ver>.tnuup              OTA bundle, gzip'd ustar (system overlay + kernel)
    freetnu-<ver>.tnuup.sha256
    <channel>.manifest               Version, Bundle, Size, SHA256, Notes...
    <channel>.manifest.sig           Ed25519 signature of the manifest (hex)
    SHA256SUMS

tnu-update downloads `<Server>/<channel>.manifest` (Server defaults to
https://github.com/tnuproject/freetnu/releases/latest/download), checks the
signature against /etc/tnu-update/keys/*.pub, then fetches the bundle.

FREETNU_ARCH=aarch64 does the same for 64-bit ARM in build/release-aarch64/:
FreeTNU-<ver>-aarch64-*.iso, freetnu-<ver>-aarch64*.tnuup, <channel>-aarch64*.manifest.

The signing key is the hex seed in $FREETNU_OTA_KEY, or keys/freetnu-ota.key.
"""
import argparse, glob, gzip, hashlib, io, os, shutil, sys, tarfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import build_rootfs as br  # noqa: E402
import ed25519  # noqa: E402

STAGE = br.STAGE
ARCH, S = br.ARCH, br.SUFFIX
KERNEL = os.path.join(ROOT, f"kernel/target/{ARCH}-unknown-none{'' if br.PC else '-softfloat'}/release/freetnu")
INITRD = br.OUT
ISO = os.path.join(ROOT, "build/freetnu.iso")
OUT = os.path.join(ROOT, "build/release" + S)

# Never shipped by an update: user data, machine state and configs the
# administrator owns (accounts, host name, network, sudoers, sources).
EXCLUDE_DIRS = ("home", "root", "tmp", "var", "run", "dev", "proc", "sys", "mnt", "media", "apps", "Applications", "boot")
EXCLUDE_FILES = {
    "etc/passwd", "etc/shadow", "etc/group", "etc/gshadow", "etc/hostname", "etc/hosts", "etc/sudoers", "etc/fstab",
    "etc/resolv.conf", "etc/wlan.conf", "etc/tnu-update.conf", "etc/bootd/tmpfiles.conf", "etc/localtime",
}
# state of the system (tnu-setup, bootctl), not part of any update
EXCLUDE_PREFIXES = ("etc/tpkg/sources", "etc/freetnu/", "etc/sysctl.d/10-profile.conf", "etc/bootd/enabled/", "etc/bootd/disabled/")


def excluded(rel):
    # (links on a system from 0.8 on; bootd makes them on an older one, userland/src/merge.rs)
    if rel in br.MERGED: return True
    if rel in EXCLUDE_FILES or rel.startswith(EXCLUDE_PREFIXES): return True
    return rel.split("/", 1)[0] in EXCLUDE_DIRS


def os_release():
    return dict((k, v.strip('"')) for k, v in (l.split("=", 1) for l in open(os.path.join(STAGE, "etc/os-release")).read().splitlines() if "=" in l))


def owned():
    """What packages installed: tpkg updates it, not the bundle."""
    out = set()
    for f in glob.glob(os.path.join(STAGE, "var/tpkg/installed/*/files")): out.update(l.lstrip("/") for l in open(f).read().splitlines())
    return out


# An edition's own bundle (stable-VARIANT.manifest): its system files are put
# aside right after `make iso EDITION=...` with `mkota.py --overlay`, before the
# next edition replaces build/rootfs; the kernel and the recovery image are the
# same for all.
OVERLAYS = os.path.join(ROOT, "build/ota-overlay" + S)


def save_overlay():
    osr, skip = os_release(), owned()
    os.makedirs(OVERLAYS, exist_ok=True)
    path = os.path.join(OVERLAYS, f"{osr['VERSION_ID']}-{osr['VARIANT_ID']}.tar")
    with tarfile.open(path, "w", format=tarfile.GNU_FORMAT) as t: add_system(t, int(time.time()), skip)
    print(f"mkota: {path} ({os.path.getsize(path) >> 20} MiB)")


def add_system(t, now, skip=()):
    def filt0(ti):
        ti.uid = ti.gid = 0; ti.uname = ti.gname = "root"; ti.mtime = now
        return ti
    def filt(ti):
        rel = ti.name[len("system/"):] if ti.name.startswith("system/") else ""
        if rel and (excluded(rel) or rel in skip): return None
        ti.uid = ti.gid = 0; ti.uname = ti.gname = "root"; ti.mtime = now
        if rel in br.SPECIAL_MODES: ti.mode = br.SPECIAL_MODES[rel]
        return ti
    # top-level entries one by one, so excluded trees are never walked
    for name in sorted(os.listdir(STAGE)):
        if not excluded(name) or name == "etc":
            t.add(os.path.join(STAGE, name), arcname=f"system/{name}", filter=filt)
    # the base system's own files under those of preinstalled packages
    base = os.path.join(STAGE, "var/tpkg/base")
    for d, _, fs in sorted(os.walk(base)):
        for f in sorted(fs):
            rel = os.path.relpath(os.path.join(d, f), base)
            if rel in skip and not excluded(rel): t.add(os.path.join(d, f), arcname=f"system/{rel}", filter=filt0)


LAST = ["system/usr/share/freetnu/etc.sums", "system/usr/lib/os-release", "system/etc/os-release"]

def build_bundle(version, codename, notes, overlay=None):
    now = int(time.time())
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.GNU_FORMAT) as t:
        def add_bytes(name, data, mode=0o644):
            ti = tarfile.TarInfo(name); ti.size = len(data); ti.mode = mode; ti.mtime = now
            t.addfile(ti, io.BytesIO(data))
        manifest = (f"Version: {version}\nCodename: {codename}\nReleased: {time.strftime('%Y-%m-%d', time.gmtime(now))}\n"
                    f"Architecture: {ARCH}\nNotes: {notes}\n").encode()
        add_bytes("UPDATE/manifest", manifest)
        add_bytes("UPDATE/post-update", b"/usr/bin/tnu-update migrate\n", 0o755)

        # The files are written in this order. What says which version this is,
        # and which settings it came with, goes last: an update that is stopped
        # before that is still the old version, and is done again.
        late = []
        if not overlay:
            b = io.BytesIO()
            with tarfile.open(fileobj=b, mode="w", format=tarfile.GNU_FORMAT) as s: add_system(s, now)
            b.seek(0)
        with (tarfile.open(overlay) if overlay else tarfile.open(fileobj=b)) as o:
            for m in o:
                if m.name.lstrip("./") in LAST: late.append((m, o.extractfile(m).read() if m.isreg() else None))
                else: t.addfile(m, o.extractfile(m) if m.isreg() else None)
        late.sort(key=lambda x: LAST.index(x[0].name.lstrip("./")))
        # (a system before 0.8 has these elsewhere until its directories are one
        # with those of /usr, and finds them there first: also if the old program
        # was stopped half way and the old kernel starts once more)
        for p in ("sbin/bootd", "usr/sbin/tnu-update", "usr/sbin/tnusnap"):
            add_bytes("system/" + p, open(os.path.join(STAGE, "usr/bin", os.path.basename(p)), "rb").read(), 0o755)
        # Not as boot/freetnu: the program of 0.7 reads the whole startup
        # partition to change that one file, with the live system that lies
        # there (1.2 GiB on a desktop), and is killed where memory is short. This
        # way it finds no kernel, and the new system writes it (tnu-update migrate).
        add_bytes(f"system/usr/lib/freetnu/kernel-{version}", open(KERNEL, "rb").read(), 0o644)
        for m, data in late: t.addfile(m, io.BytesIO(data) if data is not None else None)
        # No boot/initrd.tar: the recovery entry starts the system as it was
        # installed, and the program of 0.7 keeps everything in memory several
        # times over (with it, 4 GiB and a desktop were not enough)
    return gzip.compress(buf.getvalue(), compresslevel=9, mtime=0)


def signing_seed():
    hexkey = os.environ.get("FREETNU_OTA_KEY", "").strip()
    path = os.path.join(ROOT, "keys/freetnu-ota.key")
    if not hexkey and os.path.exists(path): hexkey = open(path).read().strip()
    return bytes.fromhex(hexkey) if hexkey else None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--channel", default="stable")
    ap.add_argument("--notes", default="")
    ap.add_argument("--require-signature", action="store_true")
    ap.add_argument("--overlay", action="store_true", help="put the staged edition's system files aside for its own bundle")
    a = ap.parse_args()
    if a.overlay: return save_overlay()
    for f in (KERNEL, INITRD, os.path.join(STAGE, "etc/os-release")):
        if not os.path.exists(f): sys.exit(f"mkota: {f} is missing: run 'make iso' first")
    osr = os_release()
    version = osr["VERSION_ID"]
    codename = osr.get("VERSION_CODENAME", "").capitalize()
    notes = " ".join((a.notes or f"FreeTNU {version}").split())
    if os.path.exists(OUT): shutil.rmtree(OUT)
    os.makedirs(OUT)

    # every edition built (make isos): FreeTNU-<version>-x86_64-<edition>.iso;
    # the OTA bundle carries the base system (the minimal edition's root)
    isos = sorted(glob.glob(os.path.join(ROOT, f"build/FreeTNU-{version}-{ARCH}-*.iso")))
    if not isos and br.PC and os.path.exists(ISO): isos = [os.path.realpath(ISO)]
    if not isos: sys.exit("mkota: there is no ISO: run 'make iso' first")
    for p in isos: shutil.copyfile(p, os.path.join(OUT, os.path.basename(p)))
    iso = f"FreeTNU-{version}-{ARCH}-minimal.iso"
    if not os.path.exists(os.path.join(OUT, iso)): iso = os.path.basename(isos[0])
    seed = signing_seed()
    if seed:
        pub = ed25519.public(seed).hex()
        shipped = [open(p).read() for p in glob.glob(os.path.join(STAGE, "etc/tnu-update/keys/*.pub"))]
        if not any(pub in s for s in shipped):
            sys.exit("mkota: the signing key does not match any key in rootfs/etc/tnu-update/keys: systems would reject this update")
    elif a.require_signature:
        sys.exit("mkota: no signing key (set FREETNU_OTA_KEY or create keys/freetnu-ota.key)")
    else:
        print("warning: no signing key: the manifest is unsigned and tnu-update will refuse it online")

    def publish(variant, overlay):
        tail = S + (f"-{variant}" if variant else "")
        data = build_bundle(version, codename, notes, overlay)
        bundle, channel = f"freetnu-{version}{tail}.tnuup", f"{a.channel}{tail}"
        open(os.path.join(OUT, bundle), "wb").write(data)
        digest = hashlib.sha256(data).hexdigest()
        open(os.path.join(OUT, bundle + ".sha256"), "w").write(f"{digest}  {bundle}\n")
        own = f"FreeTNU-{version}-{ARCH}-{variant}.iso"
        manifest = (f"Version: {version}\nCodename: {codename}\nReleased: {time.strftime('%Y-%m-%d', time.gmtime())}\n"
                    f"Channel: {a.channel}\nBuild: {osr.get('BUILD_ID', '')}\n" + (f"Variant: {variant}\n" if variant else "") +
                    f"Bundle: {bundle}\nSize: {len(data)}\nSHA256: {digest}\nISO: {own if variant else iso}\nNotes: {notes}\n").encode()
        open(os.path.join(OUT, f"{channel}.manifest"), "wb").write(manifest)
        if seed:
            sig = ed25519.sign(seed, manifest)
            assert ed25519.verify(ed25519.public(seed), manifest, sig)
            open(os.path.join(OUT, f"{channel}.manifest.sig"), "w").write(sig.hex() + "\n")
            print(f"signed {channel}.manifest with key {pub[:16]}…")

    publish("", None)
    for o in sorted(glob.glob(os.path.join(OVERLAYS, f"{version}-*.tar"))):
        publish(os.path.basename(o)[len(version) + 1:-4], o)

    with open(os.path.join(OUT, "SHA256SUMS" + S), "w") as f:
        for n in sorted(os.listdir(OUT)):
            if n != "SHA256SUMS" + S:
                f.write(f"{hashlib.sha256(open(os.path.join(OUT, n), 'rb').read()).hexdigest()}  {n}\n")
    for n in sorted(os.listdir(OUT)):
        print(f"  {n:40} {os.path.getsize(os.path.join(OUT, n)) // 1024:>8} KiB")


if __name__ == "__main__":
    main()
