"""doomgeneric — the portable Doom engine (ozkl/doomgeneric) with a FreeTNU
platform layer (doomgeneric_freetnu.c: /dev/fb0 + raw /dev/kbd).
Cross-compiled with `zig cc` as a static musl binary."""
import os, subprocess

SRC_URL = "https://github.com/ozkl/doomgeneric"

def build(ctx):
    src = os.path.join(ctx.cache, "src", "doomgeneric")
    if not os.path.isdir(src):
        subprocess.check_call(["git", "clone", "--depth=1", SRC_URL, src])
    rev = subprocess.check_output(["git", "-C", src, "rev-parse", "--short", "HEAD"]).decode().strip()
    d = os.path.join(src, "doomgeneric")
    objs = open(os.path.join(d, "Makefile.linuxvt")).read().split("SRC_DOOM = ")[1].split("\n")[0].split()
    srcs = [o[:-2] + ".c" for o in objs if o != "doomgeneric_linuxvt.o"]
    out = os.path.join(ctx.cache, "build", "doomgeneric")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    subprocess.check_call(["zig", "cc", "-target", "x86_64-linux-musl", "-static", "-O2", "-s", "-w",
        "-DNORMALUNIX", "-DLINUX", "-D_DEFAULT_SOURCE", "-I.", *srcs, os.path.join(ctx.dir, "doomgeneric_freetnu.c"), "-o", out, "-lm"], cwd=d)
    launcher = b"""#!/bin/tsh
# Doom for FreeTNU: full screen on the framebuffer console.
# Uses Freedoom by default; put a commercial doom.wad/doom2.wad in ~/.doom to play it instead.
WAD=$DOOM_IWAD
for f in $HOME/.doom/doom2.wad $HOME/.doom/doom.wad $HOME/.doom/doom1.wad /usr/share/games/doom/freedoom1.wad; do
  [ -z "$WAD" ] && [ -f $f ] && WAD=$f
done
if [ -z "$WAD" ]; then echo "doom: no IWAD found (tpkg install freedoom)"; exit 1; fi
mkdir -p $HOME/.doom
cd $HOME/.doom
exec /Applications/Doom/libexec/doomgeneric -iwad $WAD "$@"
"""
    return [{
        "meta": {"Package": "doomgeneric", "Version": f"0.1.0+git{rev}", "Type": "app", "App-Name": "Doom", "Architecture": "x86_64",
                 "Section": "games", "Depends": "freedoom", "Homepage": SRC_URL, "License": "GPL-2.0-only",
                 "Description": "Doom engine (doomgeneric) running full screen on the FreeTNU framebuffer"},
        "files": [
            {"path": "bin", "type": "dir", "mode": 0o755},
            {"path": "bin/doom", "data": launcher, "mode": 0o755},
            {"path": "libexec", "type": "dir", "mode": 0o755},
            {"path": "libexec/doomgeneric", "data": ctx.read(out), "mode": 0o755},
            {"path": "Info.plist", "data": f"Name=Doom\nVersion=git-{rev}\nExecutable=bin/doom\nCategory=Game\n".encode()},
        ],
    }]
