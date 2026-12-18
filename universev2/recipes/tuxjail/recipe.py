"""tuxjail — Linux subsystem manager (FreeTNU native, built from the FreeTNU userland)."""
import os

def build(ctx):
    doc = open(os.path.join(ctx.dir, "README.md"), "rb").read()
    return [{
        "meta": {"Package": "tuxjail", "Version": "1.0.0", "Type": "legacy", "Architecture": "x86_64", "Section": "admin",
                 "Depends": "curl", "License": "Proprietary (FreeTNU)", "Homepage": "https://github.com/tnuproject/universev2",
                 "Description": "Linux subsystem manager: install Alpine/Ubuntu userlands and run Linux apps (wine, desktops...) integrated into FreeTNU"},
        "files": [
            {"path": "usr/sbin", "type": "dir", "mode": 0o755},
            {"path": "usr/sbin/tuxjail", "data": ctx.userland_bin("tuxjail"), "mode": 0o4755},
            {"path": "var/lib/tuxjail", "type": "dir", "mode": 0o755},
            {"path": "usr/local/bin", "type": "dir", "mode": 0o755},
            {"path": "usr/share/doc/tuxjail", "type": "dir", "mode": 0o755},
            {"path": "usr/share/doc/tuxjail/README.md", "data": doc},
        ],
        "scripts": {"postinst": "#!/bin/tsh\nchmod 4755 /usr/sbin/tuxjail\necho '  tuxjail: run \"sudo tuxjail install alpine\" to create your first Linux subsystem'\n"},
    }]
