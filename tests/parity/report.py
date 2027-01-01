#!/usr/bin/env python3
"""report.py DIR: the results of both kernels side by side -> DIR/report.md"""
import glob, json, sys
d = sys.argv[1]
def ltp(s):
    r, w = {}, {}
    for f in glob.glob(f'{d}/**/ltp-{s}-*.json', recursive=True): j = json.load(open(f)); r.update(j['results']); w.update(j['why'])
    return r, w
L, _ = ltp('linux'); F, W = ltp('freetnu'); o = []
ok = [n for n in L if L[n][0] == 'pass']; good = [n for n in ok if F.get(n, ['-'])[0] == 'pass']; tcl = sum(L[n][2] for n in ok); tcf = sum(min(F.get(n, [0, 0, 0])[2], L[n][2]) for n in ok)
if ok: o += ['## Behaviour (Linux Test Project)', '', f'Of {len(ok)} tests that Linux passes FreeTNU passes **{len(good)} ({100 * len(good) / len(ok):.1f} %)**; of their {tcl} single checks {tcf} ({100 * tcf / max(tcl, 1):.1f} %).', '']
B = {}
for s in ('linux', 'linux-bare', 'freetnu'):
    for f in glob.glob(f'{d}/**/bench-{s}.json', recursive=True):
        for k, (v, u) in json.load(open(f)).items():
            x = B.setdefault(k, {}); old = x.get(s); x[s] = v if old is None else (max if u.endswith('/s') else min)(v, old); x['u'] = u
def ratio(x, s): return (x['freetnu'] / x[s] if x['u'].endswith('/s') else x[s] / x['freetnu']) if x.get(s) and x.get('freetnu') else None
def mean(v): g = 1.0; [g := g * max(q, 1e-4) ** (1 / len(v)) for q in v]; return 100 * g
# (not the same work: FreeTNU answers a read with O_DIRECT from memory when it has the page, Linux goes to the disk)
OTHER = ('read-direct-1MB', 'read-direct-4K')
fair = [q for k, x in B.items() if k not in OTHER and (q := ratio(x, 'linux-bare'))]; asis = [q for k, x in B.items() if k not in OTHER and (q := ratio(x, 'linux'))]
if asis or fair:
    A = [json.load(open(f)) for f in glob.glob(f'{d}/**/about-*.json', recursive=True)]; cpus = sorted({a['cpu'] for a in A}); bugs = sorted({a['bugs'] for a in A} - {''})
    o += ['## Speed', '', 'Processor: ' + (', '.join(cpus) or 'not noted') + (f' (known faults: {"; ".join(bugs)})' if bugs else '') + '. Figures of different runs cannot be compared: the processor is another one each time.', '']
    if fair: o += [f'With equal protection (Linux with `mitigations=off`): **{mean([min(q, 1) for q in fair]):.0f} %** of Linux\' speed, geometric mean of {len(fair)} rows where one that is faster than Linux counts as 100 %; {mean(fair):.0f} % when it counts as what it is. {sum(q >= 0.9 for q in fair)} rows reach 90 %.', '']
    else: o += ['**Not measured with equal protection**: the figures below favour FreeTNU.', '']
    if asis: o += ['Rows with a star are not in these figures: FreeTNU does not go to the disk for them, as Linux does.', '', f'Against Linux as it is delivered: {mean(asis):.0f} %. That is not a figure to quote alone: Linux protects itself against speculative attacks (Meltdown, Spectre, ...) there, which costs time, and FreeTNU does not.', '']
    pc = lambda q: f'{100 * q:.0f} %' if q else '-'
    num = lambda v: f'{v:g}' if v else '-'
    o += ['| | Linux, no mitigations | Linux | FreeTNU | | of Linux, no mitigations | of Linux |', '|---|---:|---:|---:|---|---:|---:|'] + [f'| {k}{" *" if k in OTHER else ""} | {num(x.get("linux-bare"))} | {num(x.get("linux"))} | {num(x.get("freetnu"))} | {x["u"]} | {pc(ratio(x, "linux-bare"))} | {pc(ratio(x, "linux"))} |' for k, x in B.items()] + ['']
if ok:
    bad = sorted(set(ok) - set(good), key=lambda n: ({'crash': 0, 'timeout': 1, 'fail': 2, 'skip': 3}.get(F.get(n, ['-'])[0], 4), n)); o += ['## What Linux passes and FreeTNU does not', '']
    for n in bad: o.append(f'- `{n}`: {F.get(n, ["not run"])[0]}' + (': ' + ' / '.join(x.replace("|", "\\|")[:150] for x in W[n][:2]) if n in W else ''))
open(f'{d}/report.md', 'w').write('\n'.join(o) + '\n'); print('\n'.join(o[:80]))
