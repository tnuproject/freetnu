#!/usr/bin/env python3
"""report.py DIR: the results of both kernels side by side -> DIR/report.md"""
import glob, json, os, sys
d = sys.argv[1]
def ltp(s):
    r, w = {}, {}
    for f in glob.glob(f'{d}/**/ltp-{s}-*.json', recursive=True): j = json.load(open(f)); r.update(j['results']); w.update(j['why'])
    return r, w
L, _ = ltp('linux'); F, W = ltp('freetnu'); o = []
ok = [n for n in L if L[n][0] == 'pass']; good = [n for n in ok if F.get(n, ['-'])[0] == 'pass']; tcl = sum(L[n][2] for n in ok); tcf = sum(min(F.get(n, [0, 0, 0])[2], L[n][2]) for n in ok)
if ok: o += ['## Behaviour (Linux Test Project)', '', f'Of {len(ok)} tests that Linux passes FreeTNU passes **{len(good)} ({100 * len(good) / len(ok):.1f} %)**; of their {tcl} single checks {tcf} ({100 * tcf / max(tcl, 1):.1f} %).', '']
B = {}
for s in ('linux', 'linux-bare', 'freetnu', 'freetnu-bare'):
    for f in glob.glob(f'{d}/**/bench-{s}.json', recursive=True):
        for k, (v, u) in json.load(open(f)).items():
            x = B.setdefault(k, {}); old = x.get(s); x[s] = v if old is None else (max if u.endswith('/s') else min)(v, old); x['u'] = u
def ratio(x, a, b): return (x[b] / x[a] if x['u'].endswith('/s') else x[a] / x[b]) if x.get(a) and x.get(b) else None
def mean(v): g = 1.0; [g := g * max(q, 1e-4) ** (1 / len(v)) for q in v]; return 100 * g
# (not the same work: FreeTNU answers a read with O_DIRECT from memory when it has the page, Linux goes to the disk)
OTHER = ('read-direct-1MB', 'read-direct-4K')
def rows(a, b): return [q for k, x in B.items() if k not in OTHER and (q := ratio(x, a, b))]
def line(q): return f'**{mean([min(v, 1) for v in q]):.0f} %** of Linux\' speed, geometric mean of {len(q)} rows where one that is faster than Linux counts as 100 %; {mean(q):.0f} % when it counts as what it is. {sum(v >= 0.9 for v in q)} rows reach 90 %.'
bare, asis = rows('linux-bare', 'freetnu-bare'), rows('linux', 'freetnu')
if bare or asis:
    A = {os.path.basename(f)[6:-5]: json.load(open(f)) for f in glob.glob(f'{d}/**/about-*.json', recursive=True)}; cpus = sorted({a['cpu'] for a in A.values()}); bugs = sorted({a['bugs'] for a in A.values()} - {''})
    o += ['## Speed', '', 'Processor: ' + (', '.join(cpus) or 'not noted') + (f' (known faults: {"; ".join(bugs)})' if bugs else '') + '. Figures of different runs cannot be compared: the processor is another one each time.', '']
    if bare: o += ['Both with `mitigations=off`: ' + line(bare), '']
    if asis: o += ['Both as they are delivered, with their protections against speculative attacks: ' + line(asis), '']
    says = lambda k: {x.split(':', 1)[0]: x.split(':', 1)[1].strip() for x in A.get(k, {}).get('says', [])}; theirs, ours = says('linux'), says('freetnu')
    idle = lambda t: t is None or t in ('Vulnerable', 'Vulnerable: No microcode')
    gaps = [k for k, t in theirs.items() if not idle(t) and idle(ours.get(k))]
    if theirs: o += ['What they say of it (Linux / FreeTNU): ' + '; '.join(f'{k}: {t} / {ours.get(k, "Not affected" if ours else "?")}' for k, t in sorted(theirs.items())), '']
    if gaps: o += ['That second figure flatters FreeTNU: on this processor Linux does something against these and FreeTNU does not: ' + ', '.join(gaps) + '.', '']
    o += ['Rows with a star are not in these figures: FreeTNU does not go to the disk for them, as Linux does.', '']
    pc = lambda q: f'{100 * q:.0f} %' if q else '-'
    num = lambda v: f'{v:g}' if v else '-'
    o += ['| | Linux, mitigations=off | FreeTNU, mitigations=off | | of Linux | Linux | FreeTNU | of Linux |', '|---|---:|---:|---|---:|---:|---:|---:|'] + [f'| {k}{" *" if k in OTHER else ""} | {num(x.get("linux-bare"))} | {num(x.get("freetnu-bare"))} | {x["u"]} | {pc(ratio(x, "linux-bare", "freetnu-bare"))} | {num(x.get("linux"))} | {num(x.get("freetnu"))} | {pc(ratio(x, "linux", "freetnu"))} |' for k, x in B.items()] + ['']
if ok:
    bad = sorted(set(ok) - set(good), key=lambda n: ({'crash': 0, 'timeout': 1, 'fail': 2, 'skip': 3}.get(F.get(n, ['-'])[0], 4), n)); o += ['## What Linux passes and FreeTNU does not', '']
    for n in bad: o.append(f'- `{n}`: {F.get(n, ["not run"])[0]}' + (': ' + ' / '.join(x.replace("|", "\\|")[:150] for x in W[n][:2]) if n in W else ''))
open(f'{d}/report.md', 'w').write('\n'.join(o) + '\n'); print('\n'.join(o[:80]))
