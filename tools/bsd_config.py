#!/usr/bin/env python3
"""A small config(8) for the OpenBSD code in kernel/compat/bsd.

OpenBSD describes its kernel in `files` files (which source file belongs to
which device, which devices attach where) and a configuration (which devices
this kernel has). config(8) turns the two into a list of files to compile, an
`ioconf.c` (the table autoconf walks) and one small header per optional part
(`#define NBPFILTER 0`). This script does the same from the vendored `files`
files, for the configuration in kernel/compat/bsd/freetnu/conf/FREETNU, so that
kern/subr_autoconf.c and the drivers are used unchanged.

usage: tools/bsd_config.py [--check]
  writes kernel/compat/bsd/freetnu/gen/{ioconf.c,files.list,opt/*.h}
  --check: write nothing, exit 1 if what is there differs (CI)

The configuration file:
  files PATH              read a `files` file (relative to kernel/compat/bsd);
                          its files without a condition are NOT taken (they
                          are the rest of OpenBSD's kernel)
  corefiles PATH          the same, but files without a condition are taken
  option NAME[=VALUE]     -DNAME for every C file, and `name` true in conditions
  nofile PATH             do not compile this file though its condition holds
                          (the FreeTNU glue replaces it)
  NAME at PARENT [flags N]  a device instance, as in OpenBSD's GENERIC:
                          em* at pci?    mainbus0 at root    ukphy* at mii?
"""
import os, re, sys

TOP = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "kernel", "compat", "bsd")
GEN = os.path.join(TOP, "freetnu", "gen")
CONF = os.path.join(TOP, "freetnu", "conf", "FREETNU")

def statements(path):
    """Logical lines: a statement starts in column 0, lines that start with
    white space continue it; comments go."""
    out, cur = [], None
    for raw in open(path, encoding="latin-1"):
        line = raw.split("#")[0].rstrip()
        if not line.strip(): continue
        if line[0] in " \t" and cur is not None: cur += " " + line.strip()
        else:
            if cur: out.append(cur)
            cur = line.strip()
    if cur: out.append(cur)
    return out

def locators(text):
    """{[phy = -1], [dev = -1]} -> [("phy", -1), ("dev", -1)]"""
    res = []
    for m in re.finditer(r"\[?\s*(\w+)\s*(?:=\s*(-?\w+))?\s*\]?", text.strip("{} ")):
        if m.group(1): res.append((m.group(1), int(m.group(2), 0) if m.group(2) else 0))
    return res

class Files:
    def __init__(self):
        self.attrs = {}      # name -> (locators, deps)
        self.devices = {}    # name -> (locators, attrs)
        self.attach = []     # (device, [parents], attachment name, attrs)
        self.files = []      # (path, condition or None, None | "flag" | "count")

    def read(self, path, core=False):
        for st in statements(path):
            kw, rest = (st.split(None, 1) + [""])[:2]
            if kw in ("define", "device"):
                m = re.match(r"(\w+)\s*(\{[^}]*\})?\s*(?::\s*(.*))?$", rest)
                if not m: sys.exit(f"{path}: cannot parse: {st}")
                deps = [a.strip() for a in (m.group(3) or "").split(",") if a.strip()]
                locs = locators(m.group(2)) if m.group(2) else None
                if kw == "define": self.attrs[m.group(1)] = (locs or [], deps)
                else:
                    self.devices[m.group(1)] = (locs, deps)
                    # a device with locators is something to attach to
                    if locs is not None: self.attrs[m.group(1)] = (locs, [])
            elif kw == "attach":
                m = re.match(r"(\w+)\s+at\s+([\w,\s]+?)(?:\s+with\s+(\w+))?\s*(?::\s*(.*))?$", rest)
                if not m: sys.exit(f"{path}: cannot parse: {st}")
                parents = [p.strip() for p in m.group(2).split(",") if p.strip()]
                attrs = [a.strip() for a in (m.group(4) or "").split(",") if a.strip()]
                self.attach.append((m.group(1), parents, m.group(3) or m.group(1), attrs))
            elif kw == "file":
                toks = rest.split()
                flag = None
                if toks[-1] in ("needs-flag", "needs-count"): flag = toks.pop()[6:]
                # a file without a condition belongs to every kernel: of
                # OpenBSD's own lists we take none of those, of ours all
                self.files.append((toks[0], " ".join(toks[1:]) or ("freetnu" if core else None), flag))
            # pseudo-device, major, maxusers, include ...: not for us

def truth(cond, names):
    expr = re.sub(r"[\w-]+", lambda m: str(m.group(0) in names), cond)
    return eval(expr.replace("&", " and ").replace("|", " or ").replace("!", " not "))

def main():
    check = "--check" in sys.argv
    f = Files()
    options, nofile, insts = {}, set(), []
    for st in statements(CONF):
        t = st.split()
        if t[0] == "files": f.read(os.path.join(TOP, t[1]))
        elif t[0] == "corefiles": f.read(os.path.join(TOP, t[1]), core=True)
        elif t[0] == "option":
            k, _, v = t[1].partition("=")
            options[k] = v
        elif t[0] == "nofile": nofile.add(t[1])
        elif len(t) >= 3 and t[1] == "at":
            m = re.match(r"([a-z_0-9]*[a-z_])(\d+|\*)$", t[0])
            p = re.match(r"([a-z_0-9]*[a-z_]|root)(\d+|\?)?$", t[2])
            if not m or not p: sys.exit(f"FREETNU: cannot parse: {st}")
            flags = int(t[4], 0) if len(t) > 4 and t[3] == "flags" else 0
            insts.append({"dev": m.group(1), "unit": m.group(2), "parent": p.group(1), "punit": p.group(2) or "?", "flags": flags})
        else: sys.exit(f"FREETNU: cannot parse: {st}")

    # the attributes a device carries: what can attach to it
    def carries(dev):
        seen, todo = set(), [dev] + list(f.devices[dev][1])
        for a in f.attach:
            if a[0] == dev: todo += a[3]
        while todo:
            n = todo.pop()
            if n in seen: continue
            seen.add(n)
            if n in f.attrs: todo += f.attrs[n][1]
        return seen

    # the parents of each instance, and which `attach DEV at ATTR` it uses:
    # "em* at pci?" names a device, "ukphy* at mii?" an attribute
    for i in insts:
        if i["dev"] not in f.devices: sys.exit(f"FREETNU: no device '{i['dev']}' in the files read")
        if i["parent"] == "root":
            cands = [a for a in f.attach if a[0] == i["dev"] and "root" in a[1]]
            i["parents"], i["attr"] = [], "root"
        else:
            i["parents"] = [p for p in insts if p is not i and (p["dev"] == i["parent"] or i["parent"] in carries(p["dev"])) and (i["punit"] == "?" or p["unit"] in ("*", i["punit"]))]
            if not i["parents"]: sys.exit(f"FREETNU: nothing for '{i['dev']}' to attach to (no instance is or carries '{i['parent']}')")
            got = set().union(*[carries(p["dev"]) for p in i["parents"]])
            cands = [a for a in f.attach if a[0] == i["dev"] and got & set(a[1])]
            if cands: i["attr"] = [x for x in cands[0][1] if x in got][0]
        if not cands: sys.exit(f"FREETNU: '{i['dev']}' does not attach at '{i['parent']}'")
        i["att"] = cands[0]

    # every name that is "on": devices, attachment names, attributes (closed
    # over what they depend on), options in lower case
    names = set(k.lower() for k in options) | {"freetnu"}
    def add(n):
        if n in names: return
        names.add(n)
        if n in f.attrs:
            for d in f.attrs[n][1]: add(d)
        if n in f.devices:
            for d in f.devices[n][1]: add(d)
    for i in insts:
        add(i["dev"]); add(i["att"][2])
        for a in i["att"][3]: add(a)

    # ---- files.list
    listed, seen = [], set()
    for path, cond, flag in f.files:
        if cond is None or path in nofile or path in seen: continue
        if not path.endswith(".c"): continue
        # (true only because something is absent, "!small_kernel": the rest
        # of OpenBSD's kernel again)
        if truth(cond, names) and not truth(cond, set()): listed.append(path); seen.add(path)
    out = {"files.list": "# generated by tools/bsd_config.py from freetnu/conf/FREETNU: do not edit\n" +
           "".join(f"-D{k}{'=' + v if v else ''}\n" for k, v in sorted(options.items())) + "".join(p + "\n" for p in listed)}

    # ---- opt/*.h: one per name that a needs-flag/needs-count file depends on
    counts = {}
    for i in insts: counts[i["dev"]] = counts.get(i["dev"], 0) + 1
    for path, cond, flag in f.files:
        if not flag or not cond: continue
        for n in set(re.findall(r"[\w-]+", cond)):
            v = (counts.get(n, 1) if n in names else 0) if flag == "count" else int(n in names)
            if n.upper() in options and options[n.upper()].isdigit(): v = int(options[n.upper()])
            out[f"opt/{n}.h"] = f"/* generated by tools/bsd_config.py: do not edit */\n#define N{n.upper()} {v}\n"

    # ---- ioconf.c
    idx = {id(i): n for n, i in enumerate(insts)}
    pv, loc, lines = [], [], []
    for i in insts:
        if i["parent"] == "root": i["pv"] = None; i["loc"] = None; continue
        i["pv"] = len(pv); pv += [idx[id(p)] for p in i["parents"]] + [-1]
        locs = f.attrs.get(i["attr"], ([], []))[0]
        i["loc"] = len(loc); loc += [d for _, d in locs] or [-1]
    c = ["/* generated by tools/bsd_config.py from freetnu/conf/FREETNU: do not edit */",
         "#include <sys/param.h>", "#include <sys/device.h>", ""]
    for a in sorted(set(i["att"][2] for i in insts)): c.append(f"extern const struct cfattach {a}_ca;")
    for d in sorted(set(i["dev"] for i in insts)): c.append(f"extern struct cfdriver {d}_cd;")
    c += ["", "static long loc[] = { " + ", ".join(str(x) for x in loc or [-1]) + " };",
          "static short pv[] = { " + ", ".join(str(x) for x in pv or [-1]) + " };", "",
          "struct cfdata cfdata[] = {",
          "    /* attachment, driver, unit, state, loc, flags, parents, locnames, starunit1 */"]
    for i in insts:
        star = i["unit"] == "*"
        c.append(f"    {{ &{i['att'][2]}_ca, &{i['dev']}_cd, {0 if star else i['unit']}, {'FSTATE_STAR' if star else 'FSTATE_NOTFOUND'}, "
                 f"{'loc + ' + str(i['loc']) if i['loc'] is not None else 'loc'}, {i['flags']}, {'pv + ' + str(i['pv']) if i['pv'] is not None else 'pv + ' + str(len(pv) - 1) if pv else 'pv'}, 0, 0 }},"
                 f" /* {idx[id(i)]}: {i['dev']}{i['unit']} at {i['parent']}{i['punit'] if i['parent'] != 'root' else ''} */")
    c += ["    { 0, 0, 0, 0, 0, 0, 0, 0, 0 }", "};", "",
          "short cfroots[] = { " + ", ".join(str(idx[id(i)]) for i in insts if i["parent"] == "root") + ", -1 };", "",
          "/* the drivers of this kernel, for /proc/driver and the PCI id report */",
          "struct cfdriver *const freetnu_cfdrivers[] = { " + ", ".join(f"&{d}_cd" for d in sorted(set(i["dev"] for i in insts))) + ", 0 };", ""]
    out["ioconf.c"] = "\n".join(c)

    # ---- write or compare
    stale = []
    have = set()
    for root, _, fs in os.walk(GEN):
        for n in fs: have.add(os.path.relpath(os.path.join(root, n), GEN))
    for n, text in out.items():
        p = os.path.join(GEN, n)
        old = open(p).read() if os.path.exists(p) else None
        if old != text:
            stale.append(n)
            if not check:
                os.makedirs(os.path.dirname(p), exist_ok=True)
                open(p, "w").write(text)
    for n in have - set(out):
        stale.append(n)
        if not check: os.remove(os.path.join(GEN, n))
    if check and stale:
        print("kernel/compat/bsd/freetnu/gen is out of date (run tools/bsd_config.py):", " ".join(sorted(stale)[:20]))
        return 1
    print(f"bsd_config: {len(insts)} device instances, {len(listed)} files, {len(out) - 2} option headers" + (f", {len(stale)} changed" if stale else ", nothing changed"))
    return 0

if __name__ == "__main__":
    sys.exit(main())
