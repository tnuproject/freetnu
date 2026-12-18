"""Freedoom: free game data (IWADs) for Doom engines (BSD-3-Clause)."""
import os, urllib.request, zipfile

VER = "0.13.0"
URL = f"https://github.com/freedoom/freedoom/releases/download/v{VER}/freedoom-{VER}.zip"

def build(ctx):
    z = os.path.join(ctx.cache, "src", f"freedoom-{VER}.zip")
    if not os.path.exists(z):
        os.makedirs(os.path.dirname(z), exist_ok=True)
        urllib.request.urlretrieve(URL, z)
    files = [{"path": "usr/share/games/doom", "type": "dir", "mode": 0o755}, {"path": "usr/share/doc/freedoom", "type": "dir", "mode": 0o755}]
    with zipfile.ZipFile(z) as zf:
        for n in zf.namelist():
            b = os.path.basename(n)
            if b.endswith(".wad"): files.append({"path": f"usr/share/games/doom/{b}", "data": zf.read(n)})
            elif b in ("COPYING.txt", "CREDITS.txt", "README.html"): files.append({"path": f"usr/share/doc/freedoom/{b}", "data": zf.read(n)})
    return [{"meta": {"Package": "freedoom", "Version": VER, "Type": "legacy", "Architecture": "all", "Section": "games",
                      "Homepage": "https://freedoom.github.io", "License": "BSD-3-Clause",
                      "Description": "Free Doom-compatible game data: Phase 1 (freedoom1.wad) and Phase 2 (freedoom2.wad)"},
             "files": files}]
