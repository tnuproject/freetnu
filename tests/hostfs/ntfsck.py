#!/usr/bin/env python3
"""ntfsck.py IMAGE: is this NTFS file system whole? Written apart from the
kernel's driver, so that a mistake of one is not a mistake of both.

Checked: the check words of every record and index block, the shape and order
of attributes, lists of attributes, clusters (each used once, and marked so),
records (used and marked so), directories (order, depth, numbers of blocks,
bitmap), names in records against names in directories, links, sizes, the
mirror, the index of reparse points, and the volume's mark."""
import struct
import sys

bad = []


def err(*a):
    bad.append(' '.join(str(x) for x in a))


f = open(sys.argv[1], 'rb')
boot = f.read(512)
assert boot[3:11] == b'NTFS    ', 'not NTFS'
bps, spc = struct.unpack_from('<HB', boot, 11)
if spc > 0x80:
    spc = 1 << (256 - spc)
cs = bps * spc
total, mftlcn, mirrlcn = struct.unpack_from('<QQQ', boot, 0x28)
clusters = total // spc
v = struct.unpack_from('<b', boot, 0x40)[0]
rs = 1 << -v if v < 0 else v * cs


def rd(off, n):
    f.seek(off)
    d = f.read(n)
    assert len(d) == n, 'read outside of the image'
    return d


def unfix(b, what):
    b = bytearray(b)
    o, n = struct.unpack_from('<HH', b, 4)
    if n != len(b) // 512 + 1:
        err(what, 'number of check words', n)
        return b
    w = b[o:o + 2]
    for i in range(1, n):
        e = i * 512 - 2
        if b[e:e + 2] != w:
            err(what, 'check word of sector', i)
        b[e:e + 2] = b[o + 2 * i:o + 2 * i + 2]
    return b


def runs(b, what):
    out, i, lcn = [], 0, 0
    while True:
        if i >= len(b):
            err(what, 'list of clusters without an end')
            return out
        h = b[i]
        if h == 0:
            return out
        l, p = h & 15, h >> 4
        n = int.from_bytes(b[i + 1:i + 1 + l], 'little', signed=True)
        if n <= 0:
            err(what, 'a run of', n)
            return out
        if p:
            lcn += int.from_bytes(b[i + 1 + l:i + 1 + l + p], 'little', signed=True)
            if lcn < 0 or lcn + n > clusters:
                err(what, 'clusters outside of the disk', lcn, n)
                return out
            out.append((lcn, n))
        else:
            out.append((None, n))
        i += 1 + l + p


class Attr:
    pass


def attrs(b, what):
    o = struct.unpack_from('<H', b, 0x14)[0]
    used, alloc = struct.unpack_from('<II', b, 0x18)
    if alloc != rs or used > rs or used % 8:
        err(what, 'sizes', used, alloc)
    out, last, ids = [], (0, ''), set()
    while True:
        typ = struct.unpack_from('<I', b, o)[0]
        if typ == 0xFFFFFFFF:
            if o + 8 != used:
                err(what, 'used', used, 'but the end is at', o + 8)
            return out
        a = Attr()
        a.typ = typ
        n, nonres, nl, no, a.flags, a.id = struct.unpack_from('<IBBHHH', b, o + 4)
        if n % 8 or n < 24 or o + n > used:
            err(what, 'length of an attribute', hex(typ), n)
            return out
        r = bytes(b[o:o + n])
        a.name = r[no:no + 2 * nl].decode('utf-16le') if nl else ''
        a.nonres = nonres
        if a.id in ids:
            err(what, 'an id twice', a.id)
        ids.add(a.id)
        if nonres:
            a.low, a.high, ro, a.unit = struct.unpack_from('<QqHB', r, 16)
            a.runs = runs(r[ro:], what + ' ' + hex(typ))
            if a.low == 0:
                a.alloc, a.size, a.init = struct.unpack_from('<QQQ', r, 40)
                a.packed = struct.unpack_from('<Q', r, 64)[0] if a.flags & 0x8001 else None
            if sum(x[1] for x in a.runs) != a.high - a.low + 1:
                err(what, hex(typ), 'clusters', a.low, a.high, sum(x[1] for x in a.runs))
        else:
            a.low = 0
            vl, vo, a.indexed = struct.unpack_from('<IHB', r, 16)
            a.value = r[vo:vo + vl]
            a.size = vl
            if vo % 8 or vo + vl > n:
                err(what, 'value of', hex(typ))
        key = (typ, [upcase[ord(c)] if ord(c) < 65536 and upcase else ord(c) for c in a.name])
        if out and key < last:
            err(what, 'attributes out of order')
        last = key
        out.append(a)
        o += n


upcase = None
# the file table, found by its first record
b0 = unfix(rd(mftlcn * cs, rs), 'record 0')
mft = [a for a in attrs(b0, 'record 0') if a.typ == 0x80 and not a.name][0]
mftruns = list(mft.runs)
for a in attrs(b0, 'record 0'):
    if a.typ == 0x20:
        err('the file table is in several records: not read by this check')


def data(rr, size):
    out = []
    left = size
    for lcn, n in rr:
        k = min(left, n * cs)
        out.append(bytes(k) if lcn is None else rd(lcn * cs, k))
        left -= k
        if left <= 0:
            break
    return b''.join(out)


def raw(n):
    off, at = n * rs, 0
    if rs <= cs:
        for lcn, l in mftruns:
            if off < at + l * cs:
                return rd(lcn * cs + off - at, rs)
            at += l * cs
    else:
        return b''.join(rd(_lcn(n * (rs // cs) + i) * cs, cs) for i in range(rs // cs))
    raise ValueError(n)


def _lcn(v):
    for lcn, l in mftruns:
        if v < l:
            return lcn + v
        v -= l
    raise ValueError(v)


count = mft.size // rs
up = attrs(unfix(raw(10), 'record 10'), 'record 10')
u = [a for a in up if a.typ == 0x80][0]
upcase = struct.unpack('<65536H', data(u.runs, 131072))

recs = {}
for n in range(count):
    r = raw(n)
    if r[:4] != b'FILE':
        if r[:4] != bytes(4) and n >= 24:
            err('record', n, 'magic', r[:4])
        continue
    b = unfix(r, 'record %d' % n)
    seq, links, _, flags = struct.unpack_from('<HHHH', b, 0x10)
    base = struct.unpack_from('<Q', b, 0x20)[0]
    # (mkntfs numbers the spare records 16 to 23 as 0)
    if struct.unpack_from('<I', b, 0x2C)[0] not in ((n, 0) if 16 <= n < 24 else (n,)):
        err('record', n, 'has the number', struct.unpack_from('<I', b, 0x2C)[0])
    if flags & 1:
        recs[n] = (seq, links, flags, base, attrs(b, 'record %d' % n), struct.unpack_from('<H', b, 0x28)[0])


class File:
    pass


files = {}
for n, (seq, links, flags, base, al, nextid) in recs.items():
    if al and nextid <= max(a.id for a in al):
        err('record', n, 'next id', nextid)
    if base:
        b = base & 0xFFFFFFFFFFFF
        if b not in recs or recs[b][0] != base >> 48:
            err('record', n, 'belongs to', b, 'which is not there')
        continue
    x = File()
    x.seq, x.links, x.flags = seq, links, flags
    x.attrs = {}
    x.names = []
    files[n] = x
    everything = [(n, a) for a in al]
    lst = [a for a in al if a.typ == 0x20]
    if lst:
        l = lst[0]
        v = data(l.runs, l.size) if l.nonres else l.value
        o, want, last = 0, [], None
        everything = []
        while o < len(v):
            t, ln, nl, no, low, ref, i = struct.unpack_from('<IHBBQQH', v, o)
            nm = v[o + no:o + no + 2 * nl].decode('utf-16le')
            key = (t, [upcase[ord(c)] for c in nm], low)
            if last and key < last:
                err('file', n, 'list of attributes out of order')
            last = key
            r = ref & 0xFFFFFFFFFFFF
            if r not in recs or recs[r][0] != ref >> 48 or r != n and recs[r][3] != n | seq << 48:
                err('file', n, 'list leads to record', r)
            else:
                m = [a for a in recs[r][4] if (a.typ, a.name, a.low, a.id) == (t, nm, low, i)]
                if len(m) != 1:
                    err('file', n, 'attribute', hex(t), nm, low, i, 'is not in record', r)
                else:
                    everything.append((r, m[0]))
            o += ln
            if ln < 26:
                err('file', n, 'list of attributes')
                break
        have = {r for r, _ in everything} | {n}
        for r, z in recs.items():
            if z[3] and z[3] & 0xFFFFFFFFFFFF == n:
                if r not in have:
                    err('file', n, 'record', r, 'is not in its list')
        total_attrs = sum(len(recs[r][4]) for r in have) - 1
        if total_attrs != len(everything):
            err('file', n, 'has', total_attrs, 'attributes, listed', len(everything))
        x.attrs[(0x20, '')] = l
    for r, a in everything:
        k = (a.typ, a.name)
        if a.typ == 0x30:
            x.names.append(a.value)
            if not a.indexed:
                err('file', n, 'name not marked as indexed')
        elif k in x.attrs:
            p = x.attrs[k]
            if not a.nonres or a.low != p.high + 1:
                err('file', n, 'attribute twice', hex(a.typ), a.name)
            else:
                p.runs = p.runs + a.runs
                p.high = a.high
        else:
            if a.low:
                err('file', n, 'attribute without a beginning', hex(a.typ))
            x.attrs[k] = a

# clusters
used = bytearray(clusters)
for n, x in files.items():
    for (t, nm), a in x.attrs.items():
        if not a.nonres:
            continue
        if n == 8 and nm == '$Bad':
            continue
        c = sum(l for _, l in a.runs)
        if a.alloc != c * cs or a.size > a.alloc or a.init > a.size:
            err('file', n, hex(t), nm, 'sizes', a.alloc, a.size, a.init, 'clusters', c)
        if a.size and (a.size + cs - 1) // cs != c and a.unit == 0 and n >= 24:
            err('file', n, hex(t), nm, 'has', c, 'clusters for', a.size)
        real = sum(l for lcn, l in a.runs if lcn is not None)
        if a.packed is not None and a.packed != real * cs:
            err('file', n, 'packed size', a.packed, real * cs)
        if a.packed is None and real != c:
            err('file', n, hex(t), 'holes without being sparse')
        for lcn, l in a.runs:
            if lcn is None:
                continue
            if any(used[lcn:lcn + l]):
                err('file', n, hex(t), nm, 'clusters that another has too, at', lcn)
            used[lcn:lcn + l] = b'\1' * l
bm = files[6].attrs[(0x80, '')]
bits = data(bm.runs, bm.size)
lost = both = 0
for i in range(clusters):
    m = bits[i >> 3] >> (i & 7) & 1
    if m and not used[i]:
        lost += 1
    if used[i] and not m:
        both += 1
if lost:
    err(lost, 'clusters are marked but not used')
if both:
    err(both, 'clusters are used but not marked')
rb = files[0].attrs[(0xB0, '')]
rbits = data(rb.runs, rb.size) if rb.nonres else rb.value
for n in range(count):
    m = rbits[n >> 3] >> (n & 7) & 1
    if n >= 24 and m != (n in recs):
        err('record', n, 'marked' if m else 'not marked', 'but', 'in use' if n in recs else 'free')


# indexes
def nodes(b, o, end, what):
    out = []
    while True:
        if o + 16 > end:
            err(what, 'node without an end')
            return out
        ref, ln, kl, fl = struct.unpack_from('<QHHH', b, o)
        if ln < 16 or ln % 8 or o + ln > end:
            err(what, 'entry of', ln)
            return out
        below = struct.unpack_from('<Q', b, o + ln - 8)[0] if fl & 1 else None
        out.append((ref, bytes(b[o + 16:o + 16 + kl]), below, fl & 2, bytes(b[o:o + 16])))
        o += ln
        if fl & 2:
            if o != end:
                err(what, 'something behind the end of a node', o, end)
            return out


def index(x, n, name):
    what = 'index of %d %s' % (n, name)
    root = x.attrs[(0x90, name)].value
    ibs = struct.unpack_from('<I', root, 8)[0]
    unit = cs if ibs >= cs else 512
    if root[12] != ibs // unit:
        err(what, 'clusters in a block', root[12])
    al = x.attrs.get((0xA0, name))
    bmp = x.attrs.get((0xB0, name))
    raw_ = data(al.runs, al.size) if al else b''
    seen, depths, out = set(), set(), []

    def go(ents, depth, large):
        for ref, key, below, last, _ in ents:
            if (below is not None) != large:
                err(what, 'a node with and without children')
            if below is not None:
                if below in seen or depth > 20:
                    err(what, 'block twice', below)
                    continue
                seen.add(below)
                p = below * unit
                if p + ibs > len(raw_):
                    err(what, 'block', below, 'outside')
                    continue
                b = unfix(raw_[p:p + ibs], what + ' block %d' % below)
                if b[:4] != b'INDX' or struct.unpack_from('<Q', b, 16)[0] != below:
                    err(what, 'block', below, 'is not one')
                    continue
                eo, sz, asz, big = struct.unpack_from('<IIIB', b, 0x18)
                if asz != ibs - 0x18 or sz > asz:
                    err(what, 'block', below, 'sizes', sz, asz)
                ch = nodes(b, 0x18 + eo, 0x18 + sz, what)
                if len(ch) < 2 and not big and len(seen) > 1:
                    err(what, 'empty leaf', below)
                go(ch, depth + 1, bool(big & 1))
            else:
                depths.add(depth)
            if not last:
                out.append((ref, key))
    eo, sz, asz, big = struct.unpack_from('<IIIB', root, 16)
    if 16 + sz != len(root):
        err(what, 'root', sz, len(root))
    go(nodes(root, 16 + eo, 16 + sz, what), 0, bool(big & 1))
    if len(depths) > 1:
        err(what, 'not balanced', depths)
    if bool(al) != bool(bmp):
        err(what, 'blocks without a bitmap, or the other way round')
    if bmp:
        bv = data(bmp.runs, bmp.size) if bmp.nonres else bmp.value
        marked = {i * (ibs // unit) for i in range(len(bv) * 8) if bv[i >> 3] >> (i & 7) & 1}
        if marked != seen:
            err(what, 'bitmap says', len(marked), 'blocks, there are', len(seen))
    return out


def fname(k):
    return struct.unpack_from('<%dH' % k[64], k, 66)


entries = 0
found = {}
for n, x in files.items():
    if (0x90, '$I30') not in x.attrs:
        if x.flags & 2:
            err('directory', n, 'without an index')
        continue
    if not x.flags & 2:
        err('file', n, 'with an index of names')
    l = index(x, n, '$I30')
    ks = [([upcase[c] for c in fname(k)], fname(k)) for _, k in l]
    for a, b in zip(ks, ks[1:]):
        if a >= b:
            err('directory', n, 'out of order')
            break
    for ref, k in l:
        entries += 1
        c = ref & 0xFFFFFFFFFFFF
        if c not in files or files[c].seq != ref >> 48:
            err('directory', n, 'leads to', c, 'which is not there')
            continue
        if struct.unpack_from('<Q', k)[0] != n | x.seq << 48:
            err('directory', n, 'entry says its directory is', hex(struct.unpack_from('<Q', k)[0]))
        found.setdefault(c, []).append(k)
objs = 0
for n, x in files.items():
    if n >= 24 or n in (0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11):
        if x.links != len(x.names):
            err('file', n, 'links', x.links, 'names', len(x.names))
        a = sorted((k[:8], k[64:]) for k in x.names)
        b = sorted((k[:8], k[64:]) for k in found.get(n, []))
        if a != b:
            err('file', n, 'names in the record', len(a), 'in directories', len(b))
        if n >= 24 and not x.names and x.attrs:
            err('file', n, 'has no name')
        if (0x10, '') not in x.attrs:
            if n >= 24:
                err('file', n, 'without a description')
            continue
        std = x.attrs[(0x10, '')].value
        if n >= 24:
            for k in found.get(n, []):
                d = x.attrs.get((0x80, ''))
                size = d.size if d else 0
                if struct.unpack_from('<Q', k, 48)[0] != size and not x.flags & 2:
                    err('file', n, 'size in the directory', struct.unpack_from('<Q', k, 48)[0], 'is', size)
                al = 0 if not d else (d.packed if d.packed is not None else d.alloc) if d.nonres else (d.size + 7) & ~7
                if struct.unpack_from('<Q', k, 40)[0] != al and not x.flags & 2:
                    err('file', n, 'space in the directory', struct.unpack_from('<Q', k, 40)[0], 'is', al)
                if k[8:40] != std[:32]:
                    err('file', n, 'times in the directory')
                want = struct.unpack_from('<I', std, 32)[0] & ~0x10000000 | (0x10000000 if x.flags & 2 else 0)
                if struct.unpack_from('<I', k, 56)[0] != want:
                    err('file', n, 'attributes in the directory', hex(struct.unpack_from('<I', k, 56)[0]), hex(want))
            d = x.attrs.get((0x80, ''))
            flag = struct.unpack_from('<I', std, 32)[0]
            if d and bool(d.flags & 0x8000) != bool(flag & 0x200):
                err('file', n, 'sparse in one place only')
            if ((0xC0, '') in x.attrs) != bool(flag & 0x400):
                err('file', n, 'a reparse point in one place only')

# security: every number is known
ext = {fname(k): r & 0xFFFFFFFFFFFF for r, k in index(files[11], 11, '$I30')} if 11 in files and (0x90, '$I30') in files[11].attrs else {}
name16 = lambda s: tuple(ord(c) for c in s)
if 9 in files and (0x90, '$SII') in files[9].attrs:
    known = {struct.unpack('<I', k)[0] for _, k in index(files[9], 9, '$SII')}
    index(files[9], 9, '$SDH')
    for n, x in files.items():
        s = x.attrs.get((0x10, ''))
        if n >= 24 and s and len(s.value) >= 72:
            i = struct.unpack_from('<I', s.value, 52)[0]
            if i and i not in known:
                err('file', n, 'security', i, 'is not known')
        if n >= 24 and s and not (len(s.value) >= 72 and struct.unpack_from('<I', s.value, 52)[0]) and (0x50, '') not in x.attrs:
            err('file', n, 'without security')
rp = ext.get(name16('$Reparse'))
if rp:
    have = sorted(k for _, k in index(files[rp], rp, '$R'))
    want = sorted(x.attrs[(0xC0, '')].value[:4] + struct.pack('<Q', n | x.seq << 48) for n, x in files.items() if (0xC0, '') in x.attrs)
    if have != want:
        err('reparse points:', len(want), 'files,', len(have), 'in the index')
m = files[1].attrs[(0x80, '')]
md = data(m.runs, m.size)
for i in range(min(4, len(md) // rs)):
    if md[i * rs:(i + 1) * rs] != raw(i):
        err('the mirror of record', i, 'differs')
vi = files[3].attrs[(0x70, '')].value
if struct.unpack_from('<H', vi, 10)[0]:
    err('the volume is marked', hex(struct.unpack_from('<H', vi, 10)[0]))
for x in bad[:12]:
    print('BAD', x)
if len(bad) > 12:
    print('BAD ...', len(bad), 'in all')
print('%d files, %d names, %d of %d clusters used: %s' % (len(files), entries, sum(used), clusters, 'DAMAGED' if bad else 'whole'))
sys.exit(1 if bad else 0)
