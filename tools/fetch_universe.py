#!/usr/bin/env python3
"""Download the universev2 packages the live image needs, without building
universev2 (used by CI and by anyone who only wants to build the ISO).

    python3 tools/fetch_universe.py [--all | --edition minimal|server|kde-desktop]

It reads the signed index from a universev2 checkout in ./universev2 (or
clones it), checks the Ed25519 signature, and downloads the .tpkg release
assets for the packages every edition preinstalls, the offline ones (all of them with --all,
those of one edition with --edition)
into universev2/out-glibc/, where tools/build_rootfs.py expects them.
FREETNU_ARCH=aarch64 fetches those for 64-bit ARM, into universev2/out-glibc-aarch64/.
"""
import hashlib, os, shutil, subprocess, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import build_rootfs as br  # noqa: E402
import ed25519  # noqa: E402

REPO = "https://github.com/tnuproject/universev2"
ASSETS = REPO + "/releases/download/"
UNI = br.UNIVERSE
OUT = br.UNIVERSE_OUT


def main():
    if not os.path.isdir(os.path.join(UNI, "dists")):
        subprocess.run(["git", "clone", "--depth", "1", REPO, UNI], check=True)
    idx_path = os.path.join(UNI, f"dists/glibc{br.SUFFIX}/Packages")
    text = open(idx_path, "rb").read()
    sig = bytes.fromhex(open(idx_path + ".sig").read().split()[0])
    pub = bytes.fromhex(open(os.path.join(UNI, "keys/universev2.pub")).read().split()[0])
    if not ed25519.verify(pub, text, sig):
        sys.exit("fetch_universe: index signature verification FAILED")
    idx = br.parse_index(text.decode())
    # every edition's preinstalled packages (minimal, server, kde-desktop)
    one = sys.argv[sys.argv.index("--edition") + 1] if "--edition" in sys.argv else None
    more = {"minimal": [], "server": br.SERVER_PKGS, "kde-desktop": br.DESKTOP_PKGS + br.LIVE_DESKTOP_PKGS}
    names = list(idx) if "--all" in sys.argv else br.closure(br.BASE_PKGS + br.OFFLINE_PKGS + (more[one] if one else sum(more.values(), [])), idx)
    # (names the index does not have are skipped: applications still to be ported)
    os.makedirs(OUT, exist_ok=True)
    shutil.copyfile(idx_path, os.path.join(OUT, "Packages"))
    shutil.copyfile(idx_path + ".sig", os.path.join(OUT, "Packages.sig"))
    for n in names:
        m = idx[n]
        dest = os.path.join(OUT, m["Filename"])
        want = m.get("SHA256", "")
        if os.path.exists(dest) and hashlib.sha256(open(dest, "rb").read()).hexdigest() == want:
            continue
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        url = ASSETS + m["Filename"]
        print(f"  fetching {m['Filename']}", flush=True)
        with urllib.request.urlopen(url, timeout=120) as r:
            data = r.read()
        if want and hashlib.sha256(data).hexdigest() != want:
            sys.exit(f"fetch_universe: {m['Filename']}: SHA-256 mismatch")
        open(dest, "wb").write(data)
    print(f"universev2: {len(names)} packages ready in {OUT}")


if __name__ == "__main__":
    main()
