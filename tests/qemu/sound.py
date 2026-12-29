#!/usr/bin/env python3
"""Sound cards of every kind, heard from outside.

usage: [QEMU=...] tests/qemu/sound.py [ISO] [CASE...]     (all cases: two minutes)

  board    High Definition Audio on the board: plays, records
  ac97     an AC'97 chip and nothing else
  amd      a graphics card with a codec of ATI/AMD, beside the sound of the board
  nvidia   one of NVIDIA's, on a DisplayPort
  intel    Intel's codec for displays on the link of the loudspeakers
  late     the same, without power until a display is there
  old      Intel's before Haswell
  many     two displays at one card, more than 4 GiB of memory
  sleep    a graphics card's sound after the computer has slept
  mic-1    microphones at AMD's audio coprocessor: Renoir, no other input
  mic-60   Rembrandt, beside the line input of the board; after a sleep, too
  mic-63   Phoenix: the firmware says that there are some
  mic-70   Strix, one microphone
  mic-no   the coprocessor without microphones
  mic-dead one that does not work
  mic-sof  microphones behind Intel's audio DSP
  mic-mtl  behind the newer one, Meteor Lake's; two recordings, after a sleep, too
  mic-arl  Arrow Lake's with four; the DSP does not start at first, and crashes later
  mic-bare the newer one, and a firmware that does not say how to set them up
  usb      a USB headset

The displays need a QEMU with devices/dev-testhdmi.c and devices/edid-audio.patch,
the microphones one with devices/dev-testacp.c. mic-sof, -mtl, -arl: devices/dev-testsof.c
and dev-testace.c, SOF_FIRMWARE=.../lib/firmware/intel (of the package sof-firmware) and
mke2fs; usb: devices/dev-testaudio.c.
(docs/testing.md). What was heard is in build/test/sound-CASE-*: the tones must have
the right pitch and length, without a gap. JOBS=N cases run at the same time (2).
"""
import os, re, shutil, struct, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
OUT = os.path.join(ROOT, "build/test")
QEMU = os.environ.get("QEMU", "qemu-system-x86_64")

LOGIN = ["WAIT login:", "SEND root\\n", "WAIT assword", "SEND freetnu\\n", "WAIT #"]
n = 0
def sh(cmd, slow=0):
    """Run a command and wait for its end (the mark is not in what is typed)."""
    global n
    n += 1
    return [f'SEND {cmd}; echo E"N"D{n}.\\n', f"WAIT END{n}."] + ([f"SLEEP {slow}"] if slow else [])
def card(d): return [f"SEND for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do test -e /dev/snd/pcmC{d}D0p && break; sleep 1; done\\n"] + sh("cat /proc/asound/cards")
HEAR = ["SEND for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do dmesg | grep -q -i coprocessor && break; sleep 1; done\\n"]
def acp(o, codec="hda-duplex"): return f"-device ich9-intel-hda,addr=1b.0 -device {codec},audiodev=a0 -audiodev none,id=a0 -device testacp,addr=0x10,{o}"
BOTH, LEFT = [r"left: \d+ % of the loudest, 440 Hz", r"right: \d+ % of the loudest, 880 Hz"], [r"left: \d+ % of the loudest, 440 Hz", r"right: \d+ % of the loudest, 440 Hz"]
REPORT = sh("cat /proc/asound/cards /proc/driver/sound; dmesg | grep -E 'sound|gpu:|guard|panic'")

BOARD = "-device ich9-intel-hda,addr=1b.0 -device hda-duplex,audiodev=a0 -audiodev wav,id=a0,path={out}-board.wav,out.frequency=48000"
# a graphics card: the display and its sound are two functions of one device
CARD = ("-vga none -device pcie-root-port,id=rp,slot=1,chassis=1 -device bochs-display,id=gpu,bus=rp,addr=0.0,multifunction=on "
        "-device intel-hda,id=snd,bus=rp,addr=0.1 -device hda-testhdmi,id=tv,bus=snd.0,vid={vid},out={out}-socket{more}")
def intel(vid, more=""): return "-vga none -device bochs-display -device ich9-intel-hda,id=pch,addr=1b.0 -device hda-duplex,audiodev=a0 -audiodev wav,id=a0,path={out}-board.wav,out.frequency=48000 -device hda-testhdmi,id=tv,bus=pch.0,cad=2,vid=" + vid + ",out={out}-socket" + more
SET = "MON qom-set /machine/peripheral/tv "

# case: (QEMU's arguments, kernel options, script, what is to be heard: file, [(seconds, Hz)])
# Intel's DSPs load a firmware, which comes with a disk
dsp = lambda device: f"-acpitable sig=NHLT,data={{out}}.nhlt -device {device},id=h -device hda-output,bus=h.0,audiodev=a0 -audiodev none,id=a0 -drive file={{out}}.img,format=raw,if=ide"
FIRMWARE = sh("mkdir -p /mnt/p /lib/firmware; mount /dev/sda /mnt/p; cp -r /mnt/p/intel /lib/firmware/")
SOF = {"mic-sof": ("sof/sof-tgl.ri", []), "mic-mtl": ("sof-ipc4/mtl/sof-mtl.ri", ["2", "2", "4"]), "mic-arl": ("sof-ipc4/arl/sof-arl.ri", ["4", "4"]),
       "mic-bare": ("sof-ipc4/mtl/sof-mtl.ri", ["2"])}
CASES = {
    "board": (BOARD, "", sh("sndtest 2 500") + sh("sndtest 1 1000"), [("board.wav", [(2, 500), (1, 1000)])]),
    "ac97": ("-device AC97,audiodev=a0 -audiodev wav,id=a0,path={out}-board.wav,out.frequency=48000", "", sh("sndtest 2 500") + sh("sndtest 1 1000"), [("board.wav", [(2, 500), (1, 1000)])]),
    "amd": (BOARD + " " + CARD.replace("{vid}", "0x1002aa01").replace("{more}", ""), "",
            card(1) + sh("sndtest 2 500 1") + sh("sndtest 1 700")
            # the display goes dark while something plays, and comes back: the card stays
            + ["SEND sndtest 9 900 1; echo PLAY\"ED\"\\n", "SLEEP 2", SET + "power off", "SLEEP 2", SET + "power on", "WAIT PLAYED"] + sh("sndtest 1 1000 1"),
            [("socket5", [(2, 500), ((4, 7.5), 900), (1, 1000)]), ("board.wav", [(1, 700)])]),
    "nvidia": (CARD.replace("{vid}", "0x10de0084").replace("{more}", ",dp=on"), "", card(0) + sh("sndtest 2 500"), [("socket5", [(2, 500)])]),
    "intel": (intel("0x80862812"), "snd.display=any", card(1) + sh("sndtest 2 500 1") + sh("sndtest 1 700")
              # plugged in somewhere else, and pulled out
              + [SET + "there 0", "SLEEP 6"] + sh("ls /dev/snd; cat /proc/asound/cards; echo GONE") + [SET + "there 4"] + card(1) + sh("sndtest 1 1000 1"),
              [("socket5", [(2, 500)]), ("socket7", [(1, 1000)]), ("board.wav", [(1, 700)])]),
    "late": (intel("0x80862812", ",power=off"), "snd.display=any", [SET + "power on"] + card(1) + sh("sndtest 2 500 1"), [("socket5", [(2, 500)])]),
    "old": (intel("0x80862806"), "snd.display=any", card(1) + sh("sndtest 2 500 1"), [("socket5", [(2, 500)])]),
    "many": (CARD.replace("{vid}", "0x10de0084").replace("{more}", "") + " -m 5G", "snd.display=sockets", [SET + "there 5"] + card(1)
             + ["SEND sndtest 3 500 & sndtest 3 1000 1; wait; echo BO\"TH\"\\n", "WAIT BOTH"], [("socket5", [(3, 500)]), ("socket7", [(3, 1000)])]),
    "sleep": (BOARD + " " + CARD.replace("{vid}", "0x1002aa01").replace("{more}", ""), "", card(1) + sh("sndtest 1 500 1")
              + ["SEND echo +4 > /sys/class/rtc/rtc0/wakealarm; echo freeze > /sys/power/state; echo AWA\"KE\"\\n", "WAIT AWAKE", "SLEEP 3"] + sh("sndtest 1 1000 1") + sh("sndtest 1 700"),
              [("socket5", [(1, 500), (1, 1000)]), ("board.wav", [(1, 700)])]),
    # (what the log has to say)
    "mic-1": (acp("rev=0x01", "hda-output"), "", HEAR + sh("sndtest -r 2") + sh("ls /dev/snd"), [("log", BOTH + ["revision 0x1 .heard"])]),
    "mic-60": (acp("rev=0x60"), "", HEAR + sh("sndtest -r 1") + ["SEND echo +4 > /sys/class/rtc/rtc0/wakealarm; echo freeze > /sys/power/state; echo AWA\"KE\"\\n", "WAIT AWAKE", "SLEEP 2"]
               + sh("echo AFTER; sndtest -r 1"), [("log", BOTH + ["revision 0x60 .heard", r"(?s)\nAFTER.*left: \d+ % of the loudest, 440 Hz"])]),
    "mic-63": (acp("rev=0x63") + " -acpitable sig=SSDT,rev=2,data={out}.ssdt", "", HEAR + sh("sndtest -r 2"), [("log", BOTH + ["revision 0x63 .said by the firmware"])]),
    "mic-70": (acp("rev=0x70,mics=1"), "", HEAR + sh("sndtest -r 2"), [("log", LEFT + ["revision 0x70 .heard"])]),
    "mic-no": (acp("rev=0x60,mics=0"), "", HEAR + sh("sndtest -r 1"), [("log", ["silence, so there are none", "left: silence"])]),
    "mic-dead": (acp("rev=0x60,dead=on"), "", HEAR + sh("sndtest -r 1"), [("log", ["no samples come", "left: silence"])]),
    "mic-sof": (dsp("intel-hda-dsp"), "", FIRMWARE + sh("sndtest -r 2") + sh("sndtest -r 1"), [("log", BOTH + ["digital microphones ready, firmware"])]),
    "mic-mtl": (dsp("intel-hda-ace"), "", FIRMWARE + sh("sndtest -r 2") + sh("echo AGAIN; sndtest -r 1")
                + ["SEND echo +4 > /sys/class/rtc/rtc0/wakealarm; echo freeze > /sys/power/state; echo AWA\"KE\"\\n", "WAIT AWAKE", "SLEEP 2"] + sh("echo AFTER; sndtest -r 1"),
                [("log", BOTH + ["digital microphones ready, firmware .*interface 4", r"(?s)\nAGAIN.*left: \d+ % of the loudest, 440 Hz.*\nAFTER.*left: \d+ % of the loudest, 440 Hz"])]),
    "mic-arl": (dsp("intel-hda-ace,chip=0x7728,fail=1,crash=3"), "", FIRMWARE + sh("sndtest -r 2") + sh("sndtest -r 1"), [("log", BOTH + ["digital microphones ready, firmware .*interface 4"])]),
    "mic-bare": (dsp("intel-hda-ace"), "", FIRMWARE + sh("sndtest 1 440") + sh("cat /proc/driver/sound"), [("log", ["does not say how to set them up"])]),
    "usb": (BOARD + " -device qemu-xhci -device usb-testaudio,out={out}-usb.s24", "", card(1) + sh("sndtest 2 500 1") + sh("sndtest 1 700") + sh("sndtest -r 1 1"),
            [("usb.s24", [(2, 500)]), ("board.wav", [(1, 700)]), ("log", [r"left: \d+ % of the loudest, 500 Hz"])]),
}

def ssdt():
    """What the firmware of a laptop says of its microphones, at 00:10.0."""
    def pkg(b):
        if len(b) < 63: return bytes([len(b) + 1]) + b
        return bytes([0x40 | len(b) + 2 & 15, len(b) + 2 >> 4]) + b
    num = lambda v: b"\x0c" + struct.pack("<I", v)
    name = lambda n, v: b"\x08" + n + v
    device = lambda n, b: b"\x5b\x82" + pkg(n + b)
    package = lambda *x: b"\x12" + pkg(bytes([len(x)]) + b"".join(x))
    guid = b"\x11" + pkg(num(16) + bytes.fromhex("14d8ffdaba6e8c4d8a91bc9bbf4aa301"))
    dsd = lambda k, v: name(b"_DSD", package(guid, package(package(b"\x0d" + k + b"\0", num(v)))))
    mics = device(b"DMIC", name(b"_ADR", num(2)) + dsd(b"acp-audio-device-type", 2))
    return b"\x10" + pkg(b"\\\x2e_SB_PCI0" + device(b"ACPD", name(b"_ADR", num(0x100000)) + name(b"_WOV", b"\x01") + mics))

def tones(path):
    """What was played: [(seconds, Hz, clean)]. A tone ends where a wave has another length
    than those before: at silence, at a gap, at the next tone."""
    raw = open(path, "rb").read()[44 if path.endswith(".wav") else 0:]
    s = [int.from_bytes(raw[k + 1:k + 3], "little", signed=True) for k in range(0, len(raw) - 5, 6)] if path.endswith(".s24") else [x[0] for x in struct.iter_unpack("<hh", raw[:len(raw) // 4 * 4])]
    up = [k for k in range(1, len(s)) if s[k - 1] < 0 <= s[k]]
    out, a = [], 0
    for b in range(1, len(up) + 1):
        long = (up[b - 1] - up[a]) / max(b - 1 - a, 1)
        if b < len(up) and (b - a < 2 or abs(up[b] - up[b - 1] - long) <= max(1.5, long * 0.03)): continue
        if b - a > 3 and up[b - 1] - up[a] >= 480:
            t, hz = s[up[a]:up[b - 1]], 48000 / long
            # a piece left out or played twice is a step that the tone does not have
            step = max(abs(x - y) for x, y in zip(t, t[1:]))
            out.append((len(t) / 48000, hz, step <= max(t) * 6.6 * hz / 48000 + 200))
        a = b - 1 if b - 1 > a else b
    return out

def run(name, iso, port):
    args, cmdline, script, heard = CASES[name]
    out = os.path.join(OUT, f"sound-{name}")
    for f in os.listdir(OUT):
        if f.startswith(f"sound-{name}"): os.unlink(os.path.join(OUT, f))
    open(out + ".txt", "w").write("\n".join(LOGIN + script + REPORT) + "\n")
    args = args.replace("{out}", out)
    if "-m " not in args: args += " -m 1G"
    if ".nhlt" in args:
        firmware, table = SOF[name]
        subprocess.run([sys.executable, os.path.join(ROOT, "tests/qemu/nhlt.py"), out + ".nhlt"] + table, check=True)
        with tempfile.TemporaryDirectory() as d:
            to = os.path.join(d, "intel", firmware)
            os.makedirs(os.path.dirname(to))
            shutil.copy(os.path.join(os.environ["SOF_FIRMWARE"], firmware), to)
            subprocess.run(["mke2fs", "-q", "-F", "-t", "ext2", "-d", d, out + ".img", "4M"], check=True)
    if ".ssdt" in args: open(out + ".ssdt", "wb").write(ssdt())
    if cmdline:
        open(out + ".cmdline", "w").write(cmdline)
        args += f" -fw_cfg name=opt/freetnu.cmdline,file={out}.cmdline"
    env = dict(os.environ, QS_PORT=str(port), QS_WAIT=os.environ.get("QS_WAIT", "60"), QEMU_EDID_AUDIO="1")
    r = subprocess.run([sys.executable, os.path.join(ROOT, "tools/qemu_script.py"), iso, out + ".txt", "--out", out + ".log", "--qemu-args", args + " -smp 2 -cpu max" + (" -accel kvm" if os.access("/dev/kvm", os.W_OK) else "")],
                       env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    said = r.stdout.decode(errors="replace")
    open(out + ".out", "w").write(said)
    bad = [l for l in said.splitlines() if "TIMEOUT" in l or "ERROR" in l]
    log = open(out + ".log", errors="replace").read()
    bad += [l.strip() for l in log.splitlines() if re.search(r"underrun|guard: .*failed|PANIC|WRITEI failed|no sound card", l)]
    for f, want in heard:
        if f == "log": bad += [f"not said: {w}" for w in want if not re.search(w, log.replace("\r", ""))]; continue
        p = f"{out}-{f}"
        got = tones(p) if os.path.exists(p) else []
        # (what a display that was dark has missed may have been anything: its tone in pieces)
        for i, (sec, hz) in enumerate(want):
            while isinstance(sec, tuple) and i + 1 < len(got) and all(abs(g[1] - hz) < hz * 0.01 for g in got[i:i + 2]): got[i:i + 2] = [(got[i][0] + got[i + 1][0], got[i][1], got[i][2] and got[i + 1][2])]
        long = lambda s, sec: sec[0] < s < sec[1] if isinstance(sec, tuple) else abs(s - sec) < 0.12
        fine = len(got) == len(want) and all(long(g[0], sec) and abs(g[1] - hz) < hz * 0.01 and g[2] for g, (sec, hz) in zip(got, want))
        if not fine: bad.append(f"{f}: heard {[(round(a, 2), round(b), 'clean' if c else 'broken') for a, b, c in got]}, not {want}")
    return name, bad

def main():
    a = sys.argv[1:]
    iso = a.pop(0) if a and a[0] not in CASES else os.path.join(ROOT, "build/freetnu.iso")
    names = a or list(CASES)
    os.makedirs(OUT, exist_ok=True)
    has = subprocess.run([QEMU, "-device", "help"], capture_output=True, text=True).stdout
    if "SOF_FIRMWARE" not in os.environ:
        for c in [c for c in names if c in SOF]: print(f"skipped {c}: no SOF_FIRMWARE"); names.remove(c)
    for dev in ("hda-testhdmi", "testacp", "intel-hda-dsp", "intel-hda-ace", "usb-testaudio"):
        for c in [c for c in names if dev in CASES[c][0] and dev not in has]: print(f"skipped {c}: this QEMU has no {dev}"); names.remove(c)
    failed = 0
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "2"))) as ex:
        for name, bad in ex.map(lambda x: run(x[1], iso, 4800 + 10 * x[0]), enumerate(names)):
            print(f"{'FAILED' if bad else 'ok':7} {name}", flush=True)
            for b in bad[:12]: print("       ", b)
            failed += bool(bad)
    print("all passed" if not failed else f"{failed} failed")
    return 1 if failed else 0

if __name__ == "__main__": sys.exit(main())
