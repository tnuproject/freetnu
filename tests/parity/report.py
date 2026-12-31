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
for s in ('linux', 'freetnu'):
    for f in glob.glob(f'{d}/**/bench-{s}.json', recursive=True):
        for k, (v, u) in json.load(open(f)).items():
            x = B.setdefault(k, {}); old = x.get(s); x[s] = v if old is None else (max if u.endswith('/s') else min)(v, old); x['u'] = u
rows = []
for k, x in B.items():
    if 'linux' in x and 'freetnu' in x and x['linux'] and x['freetnu']: q = x['freetnu'] / x['linux'] if x['u'].endswith('/s') else x['linux'] / x['freetnu']; rows.append((k, x['linux'], x['freetnu'], x['u'], q))
if rows:
    g = 1.0
    for r in rows: g *= max(r[4], 1e-4) ** (1 / len(rows))
    o += ['## Speed', '', f'On average (geometric mean of {len(rows)}) **{100 * g:.0f} %** of Linux\' speed.', '', '| | Linux | FreeTNU | | of Linux |', '|---|---:|---:|---|---:|'] + [f'| {k} | {a:g} | {b:g} | {u} | {100 * q:.0f} % |' for k, a, b, u, q in rows] + ['']
if ok:
    bad = sorted(set(ok) - set(good), key=lambda n: ({'crash': 0, 'timeout': 1, 'fail': 2, 'skip': 3}.get(F.get(n, ['-'])[0], 4), n)); o += ['## What Linux passes and FreeTNU does not', '']
    for n in bad: o.append(f'- `{n}`: {F.get(n, ["not run"])[0]}' + (': ' + ' / '.join(x.replace("|", "\\|")[:150] for x in W[n][:2]) if n in W else ''))
open(f'{d}/report.md', 'w').write('\n'.join(o) + '\n'); print('\n'.join(o[:80]))
