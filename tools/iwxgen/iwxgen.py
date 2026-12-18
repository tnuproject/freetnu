#!/usr/bin/env python3
"""Regenerate kernel/src/drivers/net/iwx/layout.rs from OpenBSD's if_iwxreg.h.

The iwx driver uses OpenBSD's firmware structure definitions without
transcribing them by hand: every O::/Z::/R:: name used in the driver is
looked up by compiling the C header with a host C compiler (offsetof,
sizeof, #define values), so layouts cannot drift from the reference.

    python3 tools/iwxgen/iwxgen.py /path/to/openbsd/sys/dev/pci/if_iwxreg.h

O::STRUCT__FIELD__SUB  offset of iwx_struct.field.sub (bytes)
Z::STRUCT              sizeof(struct iwx_struct)
R::NAME                value of IWX_NAME
"""
import os, re, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DRV = os.path.join(ROOT, "kernel/src/drivers/net/iwx")
PRELUDE = r'''#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#define __packed __attribute__((packed))
#define __aligned(x) __attribute__((aligned(x)))
typedef uint8_t u_int8_t; typedef uint16_t u_int16_t; typedef uint32_t u_int32_t; typedef uint64_t u_int64_t;
#define IEEE80211_ADDR_LEN 6
#define ETHER_ADDR_LEN 6
#define howmany(x, y) (((x) + ((y) - 1)) / (y))
#define nitems(a) (sizeof(a)/sizeof((a)[0]))
struct ieee80211_frame { uint8_t i_fc[2]; uint8_t i_dur[2]; uint8_t i_addr1[6]; uint8_t i_addr2[6]; uint8_t i_addr3[6]; uint8_t i_seq[2]; } __packed;
#define IEEE80211_NWID_LEN 32
static inline uint32_t le32_to_cpup(const uint32_t *p){return *p;}
#define le32toh(x) (x)
#define le16toh(x) (x)
#define htole32(x) (x)
#define htole16(x) (x)
#define IWX_POWER_KEEP_ALIVE_PERIOD_SEC 25
#define IWX_TX_RING_COUNT IWX_DEFAULT_QUEUE_SIZE
#define IWX_RX_MQ_RING_COUNT 512
#define IWX_CFG_RF_TYPE_JF2 0x105
#define IWX_CFG_RF_TYPE_JF1 0x108
#define IWX_CFG_RF_TYPE_HR2 0x10a
#define IWX_CFG_RF_TYPE_HR1 0x10c
#define IWX_STATION_ID 0
'''

def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    hdr = os.path.abspath(sys.argv[1])
    src = open(os.path.join(DRV, "mod.rs")).read()
    O = sorted(set(re.findall(r"\bO::([A-Z0-9_]+)", src)))
    Z = sorted(set(re.findall(r"\bZ::([A-Z0-9_]+)", src)))
    R = sorted(set(re.findall(r"\bR::([A-Z0-9_]+)", src)))
    lines = []
    for n in O:
        p = n.split("__")
        lines.append(f'printf("    pub const {n}: usize = %zu;\\n", offsetof(struct iwx_{p[0].lower()}, {".".join(x.lower() for x in p[1:])}));')
    for n in Z:
        lines.append(f'printf("    pub const {n}: usize = %zu;\\n", sizeof(struct iwx_{n.lower()}));')
    for n in R:
        lines.append(f'printf("    pub const {n}: u32 = %#llx;\\n", (unsigned long long)(uint32_t)(IWX_{n}));')
    with tempfile.TemporaryDirectory() as d:
        c = os.path.join(d, "g.c")
        open(c, "w").write(PRELUDE + f'#include "{hdr}"\n' + "int main(){\n" + "\n".join(lines) + "\nreturn 0;}\n")
        r = subprocess.run(["cc", "-w", "-o", os.path.join(d, "g"), c], capture_output=True, text=True)
        if r.returncode:
            sys.exit("\n".join(l for l in r.stderr.splitlines() if "error" in l))
        out = subprocess.run([os.path.join(d, "g")], capture_output=True, text=True, check=True).stdout.splitlines()
    o, z, rr = out[:len(O)], out[len(O):len(O) + len(Z)], out[len(O) + len(Z):]
    txt = ("//! Register numbers, constants and firmware structure layouts for iwx.\n"
           "//! Generated from OpenBSD sys/dev/pci/if_iwxreg.h (ISC licence) by\n"
           "//! tools/iwxgen/iwxgen.py: O = field offsets, Z = structure sizes, R = constants.\n"
           "#![allow(dead_code, non_snake_case)]\n"
           "pub mod O {\n" + "\n".join(o) + "\n}\npub mod Z {\n" + "\n".join(z) + "\n}\npub mod R {\n" + "\n".join(rr) + "\n}\n")
    open(os.path.join(DRV, "layout.rs"), "w").write(txt)
    print(f"layout.rs: {len(O)} offsets, {len(Z)} sizes, {len(R)} constants")

if __name__ == "__main__":
    main()
