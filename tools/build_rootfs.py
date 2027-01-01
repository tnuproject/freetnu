#!/usr/bin/env python3
"""Stage the FreeTNU live root filesystem and pack it as the initramfs.

* installs userland binaries (+ hard links for multi-call binaries)
* generates /etc/shadow (live root password: "freetnu", liveuser: none)
* builds the sample tpkg repository
* writes build/initrd.tar with correct ownership and permissions
"""
import glob, gzip, hashlib, io, os, re, shutil, subprocess, sys, tarfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# FREETNU_ARCH=aarch64: for 64-bit ARM (minimal and server: universev2 has no
# desktop for it yet)
ARCH = os.environ.get("FREETNU_ARCH", "x86_64")
PC = ARCH == "x86_64"
SUFFIX = "" if PC else "-" + ARCH
BIN = os.path.join(ROOT, f"userland/target/{ARCH}-unknown-none/release")
STAGE = os.path.join(ROOT, "build/rootfs" + SUFFIX)
OUT = os.path.join(ROOT, f"build/initrd{SUFFIX}.tar")
UNIVERSE = os.path.join(ROOT, "universev2")
UNIVERSE_OUT = os.path.join(UNIVERSE, "out-glibc" + SUFFIX)
DATA = os.path.join(ROOT, "rootfs/usr/share/freetnu")

def data_items(kind):
    """profiles, roles or apps: the files tnu-setup reads too (parse_item in
    userland/src/setup.rs; format: docs/design/editions-contract.md)."""
    ext, out = {"profiles": ".profile", "roles": ".role", "apps": ".app"}[kind], {}
    for f in os.listdir(os.path.join(DATA, kind)):
        if not f.endswith(ext): continue
        m = {"id": f[:-len(ext)], "packages": [], "services": [], "sysctl": []}
        for l in open(os.path.join(DATA, kind, f), encoding="utf-8").read().splitlines():
            l = l.strip()
            if not l or l.startswith("#"): continue
            k, _, v = l.split(" #", 1)[0].partition("=")
            k, v = k.strip(), v.strip()
            if k in ("packages", "services"): m[k] += v.split()
            elif k == "sysctl": m[k].append(v)
            else: m[k] = v
        out[m["id"]] = m
    return dict(sorted(out.items(), key=lambda i: (int(i[1].get("order", 100)), i[0])))

PROFILES, ROLES, APPS = data_items("profiles"), data_items("roles"), data_items("apps")
def uniq(names): return list(dict.fromkeys(names))
# what each edition's ISO carries: its profile, and the roles (server) or
# applications (desktop) marked base=yes
BASE_PKGS = PROFILES["minimal"]["packages"]
BASE_ROLES = [r for r in ROLES.values() if r.get("base") == "yes"]
BASE_APPS = [a for a in APPS.values() if a.get("base") == "yes"]
SERVER_PKGS = uniq(PROFILES["server"]["packages"] + [p for r in BASE_ROLES for p in r["packages"]])
DESKTOP_PKGS = uniq(PROFILES["desktop"]["packages"] + [p for a in BASE_APPS for p in a["packages"]])
# only on the live desktop, never in an installed system: the graphical installer
LIVE_DESKTOP_PKGS = ["calamares"]
# Editions (FREETNU_EDITION, `make iso EDITION=...`):
#   minimal      the base system (text console, tpkg, Wi-Fi, installer)
#   server       minimal + administration tools, OpenSSH (enabled), nginx
#   kde-desktop  minimal + KDE Plasma on Wayland, SDDM and the base applications
#                ("desktop", the profile's name, means the same)
EDITION = os.environ.get("FREETNU_EDITION", "kde-desktop" if os.environ.get("FREETNU_DESKTOP", "") == "1" else "minimal")
if EDITION == "desktop": EDITION = "kde-desktop"
if EDITION not in ("minimal", "server", "kde-desktop"):
    sys.exit(f"unknown edition {EDITION!r} (minimal, server, kde-desktop or desktop)")
DESKTOP = EDITION == "kde-desktop"
SERVER = EDITION == "server"
PROFILE = PROFILES["desktop" if DESKTOP else EDITION]

def desktop_config():
    """SDDM on Wayland with KWin, PAM through FreeTNU's password check."""
    def w(rel, text, mode=0o644):
        p = os.path.join(STAGE, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        if os.path.lexists(p): os.remove(p)
        open(p, "w").write(text); os.chmod(p, mode)
    # pam_permit gives pam_setcred a module that succeeds: pam_exec ignores
    # setcred, and a stack where every module is ignored fails with "Permission
    # denied" (SDDM went back to the greeter after every correct password)
    check = ("auth     required pam_exec.so expose_authtok quiet /usr/libexec/tnu-checkpass\n"
             "auth     optional pam_permit.so\n")
    # session: a private runtime directory per user, like pam_systemd/elogind
    allow = ("account  required pam_permit.so\npassword required pam_deny.so\n"
             "session  required pam_exec.so quiet /usr/libexec/tnu-session-dirs\n"
             "session  required pam_env.so readenv=0 conffile=/etc/security/freetnu-session.conf\n")
    # UDisks2 is FreeTNU's tnu-udisksd (started at boot; the udisksd of others needs udev)
    w("usr/share/dbus-1/system-services/org.freedesktop.UDisks2.service",
      "[D-BUS Service]\nName=org.freedesktop.UDisks2\nExec=/usr/libexec/tnu-udisksd\nUser=root\n")
    w("usr/libexec/tnu-session-dirs", """#!/bin/sh
# PAM session helper: /run/user/<name> owned by the user, mode 0700
[ -n "$PAM_USER" ] || exit 0
case "$PAM_TYPE" in open_session) ;; *) exit 0 ;; esac
d=/run/user/$PAM_USER
mkdir -p /run/user && chmod 755 /run/user
[ -d "$d" ] || mkdir "$d"
chown "$PAM_USER" "$d" && chmod 700 "$d"
# the desktop session is a control group of its own (named as tnu-logind names
# the session): who asks finds out by it which session a program belongs to.
# Our parent, the login service, opens the session: what it starts is in it
case "$PAM_SERVICE" in sddm|sddm-autologin)
    g=/sys/fs/cgroup/c1
    mkdir $g 2>/dev/null
    [ -d $g ] && echo $PPID > $g/cgroup.procs ;;
esac
exit 0
""", 0o755)
    w("etc/security/freetnu-session.conf", "XDG_RUNTIME_DIR DEFAULT=/run/user/@{PAM_USER}\n")
    # canonical copies: bootd's sddm.sh puts them back in /etc/pam.d, since the
    # sddm package ships Linux PAM files (pam_unix, elogind) that cannot work here
    pam = {"sddm": "# FreeTNU: passwords are checked by tnu-checkpass\n" + check + allow,
           "sddm-autologin": "auth     required pam_permit.so\n" + allow,
           "sddm-greeter": "auth     required pam_permit.so\n" + allow}
    for name, text in pam.items():
        w(f"usr/share/freetnu/pam.d/{name}", text)
        w(f"etc/pam.d/{name}", text)
    gfx = "KWIN_COMPOSE=O2 LIBGL_ALWAYS_SOFTWARE=1 XCURSOR_THEME=breeze_cursors QT_QUICK_BACKEND=software"
    w("usr/libexec/freetnu-wayland-session", """#!/bin/sh
# SDDM SessionCommand: the session gets FreeTNU's graphics settings before
# anything (KWin, D-Bus activated services) starts
for f in /etc/profile /etc/xdg/plasma-workspace/env/*.sh; do [ -r "$f" ] && . "$f"; done
export XDG_SESSION_TYPE=wayland
# SDDM passes the session's Exec= line as one string: let the shell split it
eval exec "$@"
""", 0o755)
    # sound: PipeWire (with its PulseAudio and ALSA front ends) for the session;
    # there is no systemd --user, so Plasma's XDG autostart starts it
    w("usr/libexec/freetnu-audio-session", """#!/bin/sh
# PipeWire, WirePlumber and pipewire-pulse for this session (once)
command -v pipewire >/dev/null 2>&1 || exit 0
# (without a sound card too: programs then find a server with a silent output)
[ -n "$XDG_RUNTIME_DIR" ] || exit 0
# the package has a launcher of its own, with its own autostart entry
[ -x /usr/libexec/pipewire-launcher ] && exit 0
[ -S "$XDG_RUNTIME_DIR/pipewire-0" ] && exit 0
pipewire &
sleep 1
command -v wireplumber >/dev/null 2>&1 && wireplumber &
command -v pipewire-pulse >/dev/null 2>&1 && pipewire-pulse &
wait
""", 0o755)
    w("etc/xdg/autostart/freetnu-audio.desktop", """[Desktop Entry]
Type=Application
Name=Sound (PipeWire)
Exec=/usr/libexec/freetnu-audio-session
NoDisplay=true
X-KDE-autostart-phase=1
""")
    # A session that ends hard while Plasma saves its first layout leaves a panel
    # without widgets, and Plasma shows just that ("Add Widgets...") for ever
    # after. Nobody wants such a panel: it gets the default widgets back. Also
    # drops Discover, which is not in the image, from the default launchers.
    w("usr/libexec/freetnu-panel", """#!/bin/sh
JS='
var added = 0;
/* the battery says how full it is, until somebody switches that off */
function percentage(c) {
    c.widgets("org.kde.plasma.battery").forEach(function (b) {
        b.currentConfigGroup = ["General"];
        if (String(b.readConfig("freetnuDefaults", "")) !== "") return;
        b.writeConfig("showPercentage", true);
        b.writeConfig("freetnuDefaults", "1");
    });
}
var names = ["kickoff", "pager", "icontasks", "marginsseparator", "systemtray", "digitalclock", "showdesktop"];
panels().forEach(function (p) {
    if (p.widgetIds.length === 0) {
        names.forEach(function (n) { p.addWidget("org.kde.plasma." + n); });
        added++;
    }
    percentage(p);
    p.widgets("org.kde.plasma.systemtray").forEach(function (t) {
        t.currentConfigGroup = [];
        var tray = desktopById(t.readConfig("SystrayContainmentId", ""));
        if (tray) percentage(tray);
    });
    p.widgets("org.kde.plasma.icontasks").forEach(function (t) {
        t.currentConfigGroup = ["General"];
        if (String(t.readConfig("launchers", "")) === "" && !applicationExists("org.kde.discover"))
            t.writeConfig("launchers", ["applications:systemsettings.desktop", "preferred://filemanager", "preferred://browser", "applications:org.kde.konsole.desktop"]);
    });
});
print("panels: " + panels().length + ", repaired: " + added);
'
# plasmashell answers before its panels exist: ask until there is one. That
# can take minutes on a slow machine; somebody who wants no panel has none
LOG="${XDG_RUNTIME_DIR:-/tmp}/freetnu-panel.log"
for i in $(seq 1 100); do
    if out="$(dbus-send --session --print-reply=literal --reply-timeout=20000 --dest=org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell.evaluateScript "string:$JS" 2>/dev/null)"; then
        echo "$out" > "$LOG"
        case "$out" in *"panels: 0"*) ;; *) exit 0 ;; esac
    fi
    sleep 3
done
echo "no panel after 5 minutes" >> "$LOG"
""", 0o755)
    w("etc/xdg/autostart/freetnu-panel.desktop", """[Desktop Entry]
Type=Application
Name=Panel check
Exec=/usr/libexec/freetnu-panel
NoDisplay=true
OnlyShowIn=KDE;
X-KDE-autostart-phase=0
""")
    # KDE's programs that carry old settings over to a new version run at the
    # first login of every user, although a new user has none (and some of them
    # crash there). What the image has counts as done; later ones run
    # Labels on icons (the battery's percentage, the keyboard layout) have a
    # shadow, which Qt cannot draw without a graphics driver: it leaves the
    # label out altogether. Plasma's label is inside a library, so the applets
    # get one of their own.
    badge = os.path.join(STAGE, "usr/lib/qt6/qml/org/kde/plasma/workspace/components/BadgeOverlay.qml")
    if os.path.exists(badge):
        t = open(badge).read().replace("layer.enabled: true", "layer.enabled: GraphicsInfo.api !== GraphicsInfo.Software")
        for applet, page in [("battery", "CompactRepresentation.qml"), ("keyboardlayout", "main.qml")]:
            ui = f"usr/share/plasma/plasmoids/org.kde.plasma.{applet}/contents/ui"
            f = os.path.join(STAGE, ui, page)
            if not os.path.exists(f): continue
            q = open(f).read()
            w(f"{ui}/Badge.qml", t)
            open(f, "w").write(re.sub(r"\b(WorkspaceComponents\.)?BadgeOverlay \{", "Badge {", q))
    battery = os.path.join(STAGE, "usr/share/plasma/plasmoids/org.kde.plasma.battery/contents/config/main.xml")
    if os.path.exists(battery):
        t = open(battery).read()
        open(battery, "w").write(t.replace("<default>false</default>", "<default>true</default>", 1))
    done = []
    for f in sorted(glob.glob(os.path.join(STAGE, "usr/share/kconf_update/*.upd"))):
        ids = [l[3:].strip() for l in open(f, errors="replace") if l.startswith("Id=")]
        done.append(f"[{os.path.basename(f)}]\ndone={','.join(ids)}\nmtime={int(os.stat(f).st_mtime)}\n")
    if done: w("etc/xdg/kconf_updaterc", "\n".join(done))
    w("etc/sddm.conf.d/10-freetnu.conf", f"""# FreeTNU: SDDM greeter on Wayland (KWin on the boot framebuffer)
[General]
DisplayServer=wayland
GreeterEnvironment=QT_WAYLAND_SHELL_INTEGRATION=layer-shell,QT_QPA_PLATFORM=wayland,{gfx.replace(' ', ',')}

[Wayland]
CompositorCommand=env {gfx} kwin_wayland --drm --no-global-shortcuts --no-kactivities --no-lockscreen
SessionDir=/usr/share/wayland-sessions
SessionCommand=/usr/libexec/freetnu-wayland-session

[Theme]
Current=breeze
CursorTheme=breeze_cursors

[Users]
MinimumUid=1000
MaximumUid=60000
""")
    if DESKTOP:
        # live system only: straight into Plasma as the live user (sysinstall
        # leaves this file out of the installed system, which asks for a password);
        # no automatic screen lock (it hides the desktop, and there is no password)
        w("home/liveuser/.config/kscreenlockerrc", "[Daemon]\nAutolock=false\nLockOnResume=false\n")
        w("etc/sddm.conf.d/20-live-autologin.conf", "[Autologin]\nUser=liveuser\nSession=plasma.desktop\n")
        # "Install FreeTNU" on the desktop. Executable: Plasma asks before it
        # starts a launcher outside the menu that is not
        launcher = os.path.join(STAGE, "usr/share/applications/freetnu-installer.desktop")
        if os.path.exists(launcher):
            w("home/liveuser/Desktop/freetnu-installer.desktop", open(launcher).read(), 0o755)
    hardlink(f"{STAGE}/usr/bin/tnu-auth", f"{STAGE}/usr/libexec/tnu-checkpass")
    os.makedirs(f"{STAGE}/var/lib/sddm", exist_ok=True)
# release builds set these (CI: from the git tag); dev builds keep rootfs/etc/os-release
VERSION = os.environ.get("FREETNU_VERSION", "")
CODENAME = os.environ.get("FREETNU_CODENAME", "")
BUILD_ID = os.environ.get("FREETNU_BUILD_ID", "")
if not VERSION:
    # local builds: the version of the newest release tag (git describe), so a
    # locally built ISO reports the real version instead of 0.1.0
    try:
        _tag = subprocess.run(["git", "describe", "--tags", "--abbrev=0"], capture_output=True, text=True,
                              cwd=os.path.dirname(os.path.abspath(__file__))).stdout.strip()
        # (v0.7.0-2: 0.7.0, built once more before it came out)
        if _m := re.fullmatch(r"v?(\d+\.\d+\.\d+)(-\d+)?", _tag): VERSION = _m[1]
        if not BUILD_ID:
            _rev = subprocess.run(["git", "rev-parse", "--short", "HEAD"], capture_output=True, text=True,
                                  cwd=os.path.dirname(os.path.abspath(__file__))).stdout.strip()
            if _rev: BUILD_ID = f"dev-{_rev}"
    except OSError:
        pass
# file modes that differ from the staging tree (also used by tools/mkota.py)
SPECIAL_MODES = {"etc/shadow": 0o600, "root": 0o700, "tmp": 0o1777, "var/tmp": 0o1777, "usr/bin/tnu-auth": 0o4755, "usr/bin/tuxjail": 0o4755, "usr/libexec/mail.local": 0o4755}
# offline repository on the live medium (works without network)
OFFLINE_PKGS = ["hello", "cowsay", "fortune", "fortune-data", "tuxjail", "nano"]

# every name src/bin/coreutils/main.rs answers to
COREUTILS = re.findall(r'\("([a-z0-9\[]+)", ', open(os.path.join(ROOT, "userland/src/bin/coreutils/main.rs")).read())

# empty directories of the image (git does not store empty directories)
EMPTY_DIRS = ["etc/binfmt.d", "mnt", "run", "tmp", "var/log", "var/tmp", "apps/.bin", "usr/share/freetnu", "usr/share/doc/freetnu",
              "var/tpkg/cache", "var/tpkg/lists", "var/tpkg/installed", "var/tnu-update/incoming"]

# one directory for programs and one for libraries, as CachyOS has them
MERGED = {"bin": "usr/bin", "sbin": "usr/bin", "usr/sbin": "bin", "lib": "usr/lib", "lib64": "usr/lib", "usr/lib64": "lib"}

def place(rel):
    """Where a file of a package is (userland/src/merge.rs)."""
    for a in MERGED:
        if rel == a or rel.startswith(a + "/"): return ("usr/lib" if "lib" in a else "usr/bin") + rel[len(a):]
    return rel

def install(src, dst, mode=0o755):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    shutil.copyfile(os.path.join(BIN, src), dst)
    os.chmod(dst, mode)

def hardlink(src, dst):
    if os.path.lexists(dst): os.remove(dst)
    os.link(src, dst)

def stanza(fields):
    return "".join(f"{k}: {v}\n" for k, v in fields.items() if v is not None)

def tar_bytes(entries):
    """entries: list of (path, data|None for dir, mode)"""
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.USTAR_FORMAT) as t:
        for path, data, mode in entries:
            ti = tarfile.TarInfo(path)
            ti.mtime = int(time.time()); ti.mode = mode; ti.uid = ti.gid = 0; ti.uname = ti.gname = "root"
            if data is None:
                ti.type = tarfile.DIRTYPE; t.addfile(ti)
            else:
                ti.size = len(data); t.addfile(ti, io.BytesIO(data))
    return buf.getvalue()

def parse_index(text):
    out = {}
    for block in text.split("\n\n"):
        m = dict(l.split(": ", 1) for l in block.splitlines() if ": " in l)
        if "Package" in m: out[m["Package"]] = m
    return out

def universe_index():
    p = os.path.join(UNIVERSE_OUT, "Packages")
    return parse_index(open(p).read()) if os.path.exists(p) else {}

def closure(names, idx):
    seen, todo = [], list(names)
    while todo:
        n = todo.pop(0)
        if n in seen or n not in idx: continue
        seen.append(n)
        todo += [d.strip().split()[0] for d in idx[n].get("Depends", "").split(",") if d.strip()]
    return seen

# What a Mac's file system cannot keep: owners, and names that differ in capital
# letters only (terminfo has a/ and A/). Both go straight into the image.
OWNERS, TWINS = {}, []

def preinstall(names, idx):
    """Unpack universev2 packages into the live root and register them with tpkg."""
    cases = {}  # a path in small letters -> as it was written first
    def twin(rel):
        parts = rel.split("/")
        for i in range(1, len(parts) + 1):
            p = "/".join(parts[:i])
            if cases.setdefault(p.lower(), p) != p: return True
        return False
    for d, ds, fs in os.walk(STAGE):
        for f in ds + fs:
            p = os.path.relpath(os.path.join(d, f), STAGE); cases[p.lower()] = p
    fold = os.path.exists(STAGE.upper()) if STAGE != STAGE.upper() else False
    mine = set()  # files of packages; what else they replace is kept, as tpkg does (tpkg.rs, BASE)
    def clear(dest, rel):
        if not os.path.lexists(dest) or os.path.isdir(dest) and not os.path.islink(dest): return
        if rel in mine: os.remove(dest); return
        kept = os.path.join(STAGE, "var/tpkg/base", rel)
        os.makedirs(os.path.dirname(kept), exist_ok=True)
        os.replace(dest, kept)
    for n in closure(names, idx):
        m = idx[n]
        data = open(os.path.join(UNIVERSE_OUT, m["Filename"]), "rb").read()
        if data[:2] == b"\x1f\x8b": data = gzip.decompress(data)
        files, manifest = [], b""
        with tarfile.open(fileobj=io.BytesIO(data)) as t:
            for ti in t.getmembers():
                if ti.name == "TPKG/manifest": manifest = t.extractfile(ti).read(); continue
                if not ti.name.startswith("files/"): continue
                named = ti.name[6:].rstrip("/"); rel = place(named)
                if not named or named in MERGED: continue
                if ti.issym() and rel != named or ti.issym() and place(os.path.normpath(os.path.join(os.path.dirname(rel), ti.linkname)).lstrip("/")) == rel:
                    to = place(os.path.normpath(os.path.join("/", os.path.dirname(named), ti.linkname)).lstrip("/"))
                    if to == rel: continue
                    ti.linkname = "/" + to
                dest = os.path.join(STAGE, rel)
                if ti.uid or ti.gid: OWNERS[rel] = (ti.uid, ti.gid)
                if fold and twin(rel):
                    data_ = t.extractfile(ti).read() if ti.isfile() else None
                    if not ti.islnk(): TWINS.append((rel, ti, data_)); files += [] if ti.isdir() else ["/" + rel]
                    continue
                if ti.isdir():
                    new = not os.path.isdir(dest)
                    os.makedirs(dest, exist_ok=True)
                    if new and ti.mode & 0o7777 != 0o755: SPECIAL_MODES[rel] = ti.mode & 0o7777
                    continue
                os.makedirs(os.path.dirname(dest), exist_ok=True)
                clear(dest, rel); mine.add(rel)
                if ti.issym(): os.symlink(ti.linkname, dest)
                elif ti.islnk():
                    src = os.path.join(STAGE, place(ti.linkname[6:] if ti.linkname.startswith("files/") else ti.linkname))
                    if os.path.exists(src): shutil.copyfile(src, dest); os.chmod(dest, ti.mode & 0o7777)
                elif ti.isfile():
                    open(dest, "wb").write(t.extractfile(ti).read()); os.chmod(dest, ti.mode & 0o7777 | 0o600)
                    # an ordinary user's chmod may drop these two bits silently (macOS)
                    if ti.mode & 0o6000 or ti.mode & 0o600 != 0o600: SPECIAL_MODES[rel] = ti.mode & 0o7777
                files.append("/" + rel)
        db = os.path.join(STAGE, "var/tpkg/installed", n)
        os.makedirs(db, exist_ok=True)
        # checksums of the configuration files, so tpkg can tell edits (is_conf in tpkg.rs)
        conf = [f for f in files if f.startswith("/etc/") and not f.startswith(("/etc/bootd/services/", "/etc/init.d/")) and not os.path.islink(STAGE + f)]
        if conf: open(os.path.join(db, "conffiles"), "w").write("".join(f"{hashlib.sha256(open(STAGE + f, 'rb').read()).hexdigest()}  {f}\n" for f in conf))
        open(os.path.join(db, "manifest"), "wb").write(manifest)
        open(os.path.join(db, "files"), "w").write("\n".join(files) + "\n")
        open(os.path.join(db, "origin"), "w").write("universe")
        print(f"  preinstalled {n} {m['Version']}")

def build_repo():
    """Offline repository on the live medium (file:///var/tpkg/repo)."""
    repo = os.path.join(STAGE, "var/tpkg/repo")
    os.makedirs(repo, exist_ok=True)
    idx = universe_index()
    if not idx:
        print("  warning: universev2/out is missing (clone github.com/tnuproject/universev2 into universev2/ and run"
              " tools/fetch_universe.py, or build it): offline repository is empty")
        return idx
    entries = []
    base = set(closure(BASE_PKGS, idx))  # (installed already, on the medium and on the disk)
    for n in closure(OFFLINE_PKGS, idx):
        if n in base: continue
        m = dict(idx[n])
        src = os.path.join(UNIVERSE_OUT, m["Filename"])
        os.makedirs(os.path.join(repo, os.path.dirname(m["Filename"])), exist_ok=True)
        shutil.copyfile(src, os.path.join(repo, m["Filename"]))
        entries.append("".join(f"{k}: {v}\n" for k, v in m.items()))
    open(os.path.join(repo, "Packages"), "w").write("\n".join(entries))
    os.makedirs(os.path.join(STAGE, "var/tpkg/lists"), exist_ok=True)
    open(os.path.join(STAGE, "var/tpkg/lists/local.Packages"), "w").write("\n".join(entries))
    # the full universe index too, so `tpkg search` works before the first `tpkg update`
    shutil.copyfile(os.path.join(UNIVERSE_OUT, "Packages"), os.path.join(STAGE, "var/tpkg/lists/universe.Packages"))
    return idx

def edition_config(idx):
    """os-release VARIANT and the state tnu-setup keeps (/etc/freetnu/profile):
    the edition is a profile that is already applied. For the server also the
    daemons' users (the packages' install scripts would add them) and the
    services of its default roles, enabled."""
    osr = os.path.join(STAGE, "etc/os-release")
    lines = [l for l in open(osr).read().splitlines() if not l.startswith(("VARIANT=", "VARIANT_ID="))]
    lines += [f'VARIANT="{PROFILE["variant"]}"', f"VARIANT_ID={PROFILE['variant_id']}"]
    open(osr, "w").write("\n".join(lines) + "\n")
    roles = [r for r in BASE_ROLES if r.get("default") == "yes"] if SERVER else []
    # only what is really there: an application whose package is not ported yet is left out
    apps = [a["id"] for a in BASE_APPS if all(p in idx for p in a["packages"])] if DESKTOP and idx else []
    etc = os.path.join(STAGE, "etc/freetnu")
    os.makedirs(etc, exist_ok=True)
    open(os.path.join(etc, "profile"), "w").write("# written by tnu-setup: change it with `sudo tnu-setup`\n"
        f"PROFILE={PROFILE['id']}\nROLES={' '.join(r['id'] for r in roles)}\nAPPS={' '.join(apps)}\n")
    # the live medium; sysinstall leaves this file out of the installed system
    open(os.path.join(etc, "live"), "w").close()
    if PROFILE["sysctl"]:
        os.makedirs(os.path.join(STAGE, "etc/sysctl.d"), exist_ok=True)
        open(os.path.join(STAGE, "etc/sysctl.d/10-profile.conf"), "w").write(
            f"# profile {PROFILE['id']}: written by tnu-setup, replaced when the profile changes\n"
            "# (your own settings: /etc/sysctl.conf or another file in this directory)\n" + "\n".join(PROFILE["sysctl"]) + "\n")
    if not SERVER or not idx: return
    os.makedirs(os.path.join(STAGE, "etc/bootd/enabled"), exist_ok=True)
    for sv in PROFILE["services"] + [x for r in roles for x in r["services"]]:
        open(os.path.join(STAGE, "etc/bootd/enabled", sv), "w").close()
    # what PROFILE.setup does on a running system
    os.makedirs(os.path.join(STAGE, "etc/cron.d"), exist_ok=True)
    for d in ("hourly", "daily", "weekly", "monthly"): os.makedirs(os.path.join(STAGE, "etc/periodic", d), exist_ok=True)
    shutil.copyfile(os.path.join(DATA, "conf/cron-periodic"), os.path.join(STAGE, "etc/cron.d/freetnu-periodic"))

def stamp_version():
    """Write the release version into os-release and motd."""
    if not (VERSION or BUILD_ID): return
    osr = os.path.join(STAGE, "etc/os-release")
    f = dict(l.split("=", 1) for l in open(osr).read().splitlines() if "=" in l)
    ver = VERSION or f["VERSION_ID"]
    code = CODENAME or f.get("VERSION_CODENAME", "genesis").capitalize()
    f["VERSION"] = f'"{ver} ({code})"'; f["VERSION_ID"] = ver
    f["VERSION_CODENAME"] = code.lower(); f["PRETTY_NAME"] = f'"FreeTNU {ver} {code}"'
    f["HOME_URL"] = '"https://github.com/tnuproject/freetnu"'
    if BUILD_ID: f["BUILD_ID"] = BUILD_ID
    open(osr, "w").write("".join(f"{k}={v}\n" for k, v in f.items()))
    motd = os.path.join(STAGE, "etc/motd")
    if os.path.exists(motd):
        m = re.sub(r'FreeTNU [0-9][^ ]* "[^"]*"', f'FreeTNU {ver} "{code}"', open(motd).read(), count=1)
        open(motd, "w").write(m)

def install_limine():
    """Boot loader files sysinstall copies to the target disk. The `limine`
    host tool (for BIOS installs) is built as a static Linux binary and runs
    through FreeTNU's Linux ABI."""
    lim = os.path.join(ROOT, "third_party/limine")
    dst = f"{STAGE}/usr/share/limine"
    os.makedirs(dst, exist_ok=True)
    for f in ["BOOTX64.EFI", "BOOTIA32.EFI", "limine-bios.sys"] if PC else ["BOOTAA64.EFI"]:
        # (the newer one for UEFI, see the Makefile; it does not start our kernel for ARM)
        for d in [os.path.join(lim, "new")] * (PC and f.endswith(".EFI")) + [lim]:
            if os.path.exists(os.path.join(d, f)):
                shutil.copy(os.path.join(d, f), os.path.join(dst, f))
                break
    if not PC: return
    tool = os.path.join(lim, "limine-linux")
    if not os.path.exists(tool) and shutil.which("zig"):
        subprocess.run(["zig", "cc", "-target", "x86_64-linux-musl", "-static", "-O2", "-s", "-std=c99", "-D_GNU_SOURCE",
                        os.path.join(lim, "limine.c"), "-o", tool], check=False)
    if not os.path.exists(tool) and sys.platform == "linux" and shutil.which("gcc"):
        subprocess.run(["gcc", "-static", "-O2", "-s", "-std=c99", "-D_GNU_SOURCE", os.path.join(lim, "limine.c"), "-o", tool], check=False)
    if os.path.exists(tool):
        shutil.copy(tool, os.path.join(dst, "limine"))
        os.chmod(os.path.join(dst, "limine"), 0o755)
    else:
        print("warning: limine-linux not built (needs zig, or gcc on Linux): installed disks will boot on UEFI only")

def install_terminfo():
    """Compile the `freetnu` terminfo entry (TERM of the console), so ncurses
    programs such as nano work. Without tic, login falls back to TERM=linux."""
    src = os.path.join(ROOT, "tools/terminfo/freetnu.ti")
    tic = shutil.which("tic")
    if not tic:
        print("warning: tic not found: no terminfo entry for TERM=freetnu (login will use TERM=linux)")
        return
    tmp = os.path.join(ROOT, "build/terminfo")
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    r = subprocess.run([tic, "-o", tmp, src], capture_output=True, text=True)
    built = [os.path.join(d, f) for d, _, fs in os.walk(tmp) for f in fs if f == "freetnu"]
    if r.returncode != 0 or not built:
        print("warning: tic failed: " + r.stderr.strip()); return
    for base in ("etc/terminfo", "usr/share/terminfo"):
        dst = os.path.join(STAGE, base, "f")
        os.makedirs(dst, exist_ok=True)
        shutil.copyfile(built[0], os.path.join(dst, "freetnu"))

def zoneinfo():
    """Compile the time zone database (rootfs/usr/share/zoneinfo/tzdata.zi,
    IANA tz, public domain) into TZif files with zic, as FreeBSD does."""
    zi = os.path.join(STAGE, "usr/share/zoneinfo")
    zic = shutil.which("zic") or ("/usr/sbin/zic" if os.path.exists("/usr/sbin/zic") else None)
    if zic:
        r = subprocess.run([zic, "-b", "fat", "-d", zi, os.path.join(zi, "tzdata.zi")], capture_output=True, text=True)
        if r.returncode == 0 and os.path.exists(os.path.join(zi, "Europe/Rome")):
            return
        print("warning: zic failed: " + r.stderr.strip()[:300])
    # no zic: copy the build host's compiled zones
    host = "/usr/share/zoneinfo"
    if not os.path.isdir(host):
        print("warning: no zic and no host zoneinfo: only UTC will be available"); return
    for d in os.listdir(host):
        if d in ("posix", "right", "posixrules") or d.endswith(".tab") or d.endswith(".zi") or d.startswith("+"): continue
        s, t = os.path.join(host, d), os.path.join(zi, d)
        if os.path.isdir(s): shutil.copytree(s, t, dirs_exist_ok=True)
        elif os.path.isfile(s): shutil.copyfile(s, t)

# a password "of day 0" would have to be changed at the first login
DAY = 20000

def shadow_hash(pw):
    salt = os.urandom(8).hex()
    return f"$tnu${salt}${hashlib.sha256((salt + pw).encode()).hexdigest()}"

def main():
    if os.path.exists(STAGE): shutil.rmtree(STAGE)
    shutil.copytree(os.path.join(ROOT, "rootfs"), STAGE, symlinks=True)
    for d in ("usr/bin", "usr/lib"): os.makedirs(os.path.join(STAGE, d), exist_ok=True)
    for a, b in MERGED.items(): os.symlink(b, os.path.join(STAGE, a))
    for d in EMPTY_DIRS: os.makedirs(os.path.join(STAGE, d), exist_ok=True)
    zoneinfo()
    # UTC until the installer or the user chooses: without the file Plasma's
    # clock has no local zone and shows nothing
    lt = os.path.join(STAGE, "etc/localtime")
    if not os.path.lexists(lt): os.symlink("/usr/share/zoneinfo/UTC", lt)
    # /var/run and /var/lock point into /run, like on Linux (dbus, seatd, sddm use
    # them); fusermount3 looks at /etc/mtab
    for l, t in [("var/run", "../run"), ("var/lock", "../run/lock"), ("etc/mtab", "../proc/self/mounts")]:
        if not os.path.lexists(os.path.join(STAGE, l)): os.symlink(t, os.path.join(STAGE, l))
    # its name until 0.5
    os.symlink("apps", os.path.join(STAGE, "Applications"))
    install("bootd", f"{STAGE}/sbin/bootd")
    install("bootctl", f"{STAGE}/usr/bin/bootctl")
    hardlink(f"{STAGE}/usr/bin/bootctl", f"{STAGE}/usr/bin/systemctl")
    install("unit-run", f"{STAGE}/usr/libexec/unit-run")
    hardlink(f"{STAGE}/usr/libexec/unit-run", f"{STAGE}/usr/bin/systemd-tmpfiles")
    for n in ["poweroff", "reboot", "halt", "shutdown"]: os.symlink("/usr/bin/bootctl", f"{STAGE}/sbin/{n}")
    install("login", f"{STAGE}/sbin/login")
    install("tsh", f"{STAGE}/bin/tsh")
    for n in ["sh", "bash"]: os.symlink("tsh", f"{STAGE}/usr/bin/{n}")
    install("coreutils", f"{STAGE}/bin/coreutils")
    for n in COREUTILS: hardlink(f"{STAGE}/bin/coreutils", f"{STAGE}/bin/{n}")
    install("tnu-auth", f"{STAGE}/usr/bin/tnu-auth", 0o4755)
    for n in ["su", "sudo", "passwd", "chpasswd", "chsh", "pkexec"]: hardlink(f"{STAGE}/usr/bin/tnu-auth", f"{STAGE}/usr/bin/{n}")
    os.makedirs(f"{STAGE}/usr/sbin", exist_ok=True)
    install("accounts", f"{STAGE}/usr/sbin/useradd")
    for n in ["adduser", "usermod", "userdel", "deluser", "groupadd", "addgroup", "groupmod", "groupdel", "delgroup", "gpasswd", "chage", "pwck", "systemd-sysusers"]: hardlink(f"{STAGE}/usr/sbin/useradd", f"{STAGE}/usr/sbin/{n}")
    install("netutils", f"{STAGE}/sbin/netutils")
    for n in ["ifconfig", "route", "dhclient", "arp", "timesync", "ntpdate", "wwan"]: hardlink(f"{STAGE}/sbin/netutils", f"{STAGE}/sbin/{n}")
    for n in ["ping", "ping6", "netstat", "host", "nslookup", "nc", "httpget"]: hardlink(f"{STAGE}/sbin/netutils", f"{STAGE}/bin/{n}")
    install("tpkg", f"{STAGE}/usr/bin/tpkg")
    install("tnusnap", f"{STAGE}/usr/sbin/tnusnap")
    install("tnudisk", f"{STAGE}/usr/sbin/tnudisk")
    install("wifi", f"{STAGE}/usr/bin/wifi")
    install("bluetooth", f"{STAGE}/usr/bin/bluetooth")
    install("rfkill", f"{STAGE}/usr/sbin/rfkill")
    install("tnu-btd", f"{STAGE}/usr/libexec/tnu-btd")
    install("tnu-obexd", f"{STAGE}/usr/libexec/tnu-obexd")
    install("mail", f"{STAGE}/usr/bin/mail")
    hardlink(f"{STAGE}/usr/bin/mail", f"{STAGE}/usr/bin/mailx")
    install("mail-local", f"{STAGE}/usr/libexec/mail.local")
    os.makedirs(f"{STAGE}/var/mail", exist_ok=True)
    hardlink(f"{STAGE}/usr/bin/wifi", f"{STAGE}/sbin/wlanctl")
    install("tnu-update", f"{STAGE}/usr/sbin/tnu-update")
    install("tnu-logind", f"{STAGE}/usr/libexec/tnu-logind")
    install("tnu-nmd", f"{STAGE}/usr/libexec/tnu-nmd")
    install("tnu-upowerd", f"{STAGE}/usr/libexec/tnu-upowerd")
    install("tnu-journald", f"{STAGE}/usr/libexec/tnu-journald")
    install("tnu-polkitd", f"{STAGE}/usr/libexec/tnu-polkitd")
    os.makedirs(f"{STAGE}/usr/lib/polkit-1", exist_ok=True)
    hardlink(f"{STAGE}/usr/bin/tnu-auth", f"{STAGE}/usr/lib/polkit-1/polkit-agent-helper-1")
    install("tnu-udisksd", f"{STAGE}/usr/libexec/tnu-udisksd")
    install("tnu-updated", f"{STAGE}/usr/libexec/tnu-updated")
    # invidio belongs to the desktop; the other editions get it from universev2
    if DESKTOP: install("invidio", f"{STAGE}/usr/bin/invidio")
    else:
        for f in ("services/35-invidio.service", "scripts/invidio.sh"): os.remove(f"{STAGE}/etc/bootd/{f}")
    install("sndtest", f"{STAGE}/usr/bin/sndtest")
    install("tnufw", f"{STAGE}/usr/sbin/tnufw")
    install("sysinstall", f"{STAGE}/usr/sbin/sysinstall")
    install("tnu-setup", f"{STAGE}/usr/sbin/tnu-setup")
    install_limine()
    install_terminfo()
    # the graphics and wireless drivers, for the kernel of this image only (make kmods)
    mods = os.path.join(ROOT, "build/kmods")
    if PC and os.path.isdir(mods): shutil.copytree(mods, f"{STAGE}/lib/modules/freetnu", dirs_exist_ok=True)
    for doc in ["README.md", "ROADMAP.md"]:
        if os.path.exists(os.path.join(ROOT, doc)): shutil.copyfile(os.path.join(ROOT, doc), f"{STAGE}/usr/share/doc/freetnu/{doc}")
    # the Handbook and the documents its chapters link to (the manual pages are in rootfs/usr/share/man)
    if os.path.isdir(os.path.join(ROOT, "docs/handbook")):
        shutil.copytree(os.path.join(ROOT, "docs/handbook"), f"{STAGE}/usr/share/doc/freetnu/handbook")
        for doc in sorted(f for f in os.listdir(os.path.join(ROOT, "docs")) if f.endswith(".md")): shutil.copyfile(os.path.join(ROOT, "docs", doc), f"{STAGE}/usr/share/doc/freetnu/{doc}")
    with open(f"{STAGE}/etc/shadow", "w") as f:
        f.write(f"root:{shadow_hash('freetnu')}:{DAY}:0:99999:7:::\nliveuser::{DAY}:0:99999:7:::\nnobody:!:{DAY}:0:99999:7:::\n")
    # programs and libraries of the base system: tnu-setup never removes a
    # package that replaced one of these (dash's /bin/sh), it would leave a hole
    base = sorted("/" + os.path.relpath(os.path.join(d, f), STAGE) for top in ("bin", "sbin", "lib", "usr/bin", "usr/sbin", "usr/lib", "usr/libexec")
                  for d, _, fs in os.walk(os.path.join(STAGE, top)) for f in fs)
    open(f"{STAGE}/usr/share/freetnu/base-files", "w").write("\n".join(base) + "\n")
    idx = build_repo()
    if idx:
        for n in uniq(BASE_PKGS + (DESKTOP_PKGS + LIVE_DESKTOP_PKGS if DESKTOP else []) + (SERVER_PKGS if SERVER else [])):
            if n not in idx: print(f"  warning: {n} is not in universev2 yet: left out of this image")
        preinstall(BASE_PKGS + (DESKTOP_PKGS + LIVE_DESKTOP_PKGS if DESKTOP else []) + (SERVER_PKGS if SERVER else []), idx)
        # caches the package triggers build (GSettings, MIME, fonts...): made on first boot
        os.makedirs(f"{STAGE}/var/tpkg", exist_ok=True)
        open(f"{STAGE}/var/tpkg/triggers-pending", "w").write("all\n")
    # SDDM/PAM/session settings: inert until sddm is installed (desktop ISO
    # or desktop-install on any FreeTNU system)
    desktop_config()
    edition_config(idx)
    os.makedirs(f"{STAGE}/etc/tpkg/keys", exist_ok=True)
    pub = os.path.join(UNIVERSE, "keys/universev2.pub")
    if os.path.exists(pub): shutil.copyfile(pub, f"{STAGE}/etc/tpkg/keys/universev2.pub")
    if not PC:
        # the packages for this processor
        p = f"{STAGE}/etc/tpkg/sources.list"
        t = open(p).read(); line = "https://github.com/tnuproject/universev2 glibc\n"
        assert line in t
        open(p, "w").write(t.replace(line, line.replace(" glibc", " glibc" + SUFFIX)))
    stamp_version()
    open(f"{STAGE}/usr/share/freetnu/ota-edition", "w").write(f"{EDITION} {VERSION}\n")
    # what /etc looks like before anybody changes it (tnu-update.rs, ETC_SUMS)
    with open(f"{STAGE}/usr/share/freetnu/etc.sums", "w") as o:
        for d, _, fs in sorted(os.walk(f"{STAGE}/etc")):
            for f in sorted(fs):
                p = os.path.join(d, f)
                if os.path.isfile(p) and not os.path.islink(p): o.write(f"{hashlib.sha256(open(p, 'rb').read()).hexdigest()}  {os.path.relpath(p, STAGE)}\n")

    special = SPECIAL_MODES
    def filt(ti):
        rel = ti.name[2:] if ti.name.startswith("./") else ti.name
        ti.uid = ti.gid = 0; ti.uname = ti.gname = "root"
        if rel == "home/liveuser" or rel.startswith("home/liveuser/"):
            ti.uid = ti.gid = 1000; ti.uname = ti.gname = "liveuser"
        if rel in OWNERS: ti.uid, ti.gid = OWNERS[rel]; ti.uname = ti.gname = ""
        if rel in special: ti.mode = special[rel]
        ti.mtime = int(time.time())
        return ti
    with tarfile.open(OUT, "w", format=tarfile.GNU_FORMAT) as t: # (names of any length)
        t.add(STAGE, arcname=".", filter=filt)
        for rel, ti, data in TWINS:
            ti.name, ti.pax_headers = "./" + rel, {}
            t.addfile(filt(ti), io.BytesIO(data) if data is not None else None)
    print(f"initrd: {OUT} ({os.path.getsize(OUT) // 1024} KiB)")

if __name__ == "__main__":
    main()
