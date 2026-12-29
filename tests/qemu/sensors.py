#!/usr/bin/env python3
"""Temperatures: a thermal zone of ACPI (41.0 degrees) and an NVMe disk (QEMU's says 50).

usage: tests/qemu/sensors.py [ISO]        (half a minute; what was said is in build/test/sound-sensors.log)
"""
import os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import sound

def zone():
    def pkg(b): return bytes([len(b) + 1]) + b
    name = lambda n, v: b"\x08" + n + b"\x0b" + struct.pack("<H", v)
    # in tenths of a kelvin
    return b"\x10" + pkg(b"\\_TZ_" + b"\x5b\x85" + pkg(b"TZ00" + name(b"_TMP", 2732 + 410) + name(b"_CRT", 2732 + 1000)))

sound.ssdt = zone
SAY = "for f in /sys/class/hwmon/hwmon*/ /sys/class/thermal/thermal_zone*/; do echo $f; for g in name temp1_label temp1_input type temp; do test -e $f$g && echo $g=`cat $f$g`; done; done"
sound.CASES = {"sensors": ("-acpitable sig=SSDT,rev=2,data={out}.ssdt -drive file={out}.img,format=raw,if=none,id=d -device nvme,serial=1,drive=d", "",
    ["SLEEP 3"] + sound.sh(SAY), [("log", [r"name=nvme", r"temp1_input=50\d\d\d", r"temp=41000", r"type=\S+"])])}

if __name__ == "__main__":
    os.makedirs(sound.OUT, exist_ok=True)
    img = os.path.join(sound.OUT, "sound-sensors.img")
    run = sound.subprocess.run
    def with_disk(*a, **k):
        open(img, "wb").truncate(16 << 20)
        return run(*a, **k)
    sound.subprocess.run = with_disk
    name, bad = sound.run("sensors", sys.argv[1] if len(sys.argv) > 1 else os.path.join(sound.ROOT, "build/freetnu.iso"), 4790)
    print("FAILED" if bad else "ok     ", name)
    for b in bad: print("       ", b)
    sys.exit(1 if bad else 0)
