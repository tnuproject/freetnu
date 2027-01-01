#!/usr/bin/env python3
"""Run the tests of tests/parity on FreeTNU or on Linux, in QEMU.

    host.py freetnu|freetnu-bare|linux|linux-bare DISK OUT [--iso ISO] [--kernel VMLINUZ --initrd I] [--shard K/N] [--only REGEX] [--bench] [--smp 4] [--mem 4G]

The two `-bare` ones (only for --bench) run with mitigations=off. They are the
ones to compare: as they are delivered the two kernels do not protect against the
same things on every processor, and what Linux does more is no merit of FreeTNU.
--words W: other words for FreeTNU's command line.

A test that stops the system is counted as "crash" (the console is kept), and the
rest goes on after a new start. The disk is never changed (snapshot).
"""
import argparse, json, os, re, socket, subprocess, sys, time

a = argparse.ArgumentParser(); a.add_argument('system'); a.add_argument('disk'); a.add_argument('out')
a.add_argument('--iso'); a.add_argument('--kernel'); a.add_argument('--initrd'); a.add_argument('--shard', default='1/1'); a.add_argument('--only', default=''); a.add_argument('--bench', action='store_true')
a.add_argument('--smp', default='4'); a.add_argument('--mem', default='4G'); a.add_argument('--port', type=int, default=4700); a.add_argument('--quiet', type=int, default=150); a.add_argument('--minutes', type=float, default=45); a.add_argument('--words', default=''); a.add_argument('--first', type=int, default=0); a.add_argument('--last', type=int, default=0); a.add_argument('--verbose', action='store_true')
o = a.parse_args(); os.makedirs(o.out, exist_ok=True); t_end = time.time() + o.minutes * 60
kvm = ['-enable-kvm', '-cpu', 'host'] if os.access('/dev/kvm', os.W_OK) else ['-cpu', 'max,-avx2']
log = open(f'{o.out}/console-{o.system}.txt', 'ab')
own = o.system.startswith('freetnu'); words = o.words or ('mitigations=off' if o.system == 'freetnu-bare' else '')
if own and words:
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)) + '/../qemu')
    import net_test; o.iso = net_test.with_cmdline(o.iso, f'{o.iso}.{o.port}', words)

class VM:
    def __init__(s):
        c = [os.environ.get('QEMU', 'qemu-system-x86_64'), '-M', 'q35', *kvm, '-m', o.mem, '-smp', o.smp, '-display', 'none', '-no-reboot', '-serial', f'tcp:127.0.0.1:{o.port},server=on,wait=on',
             '-drive', f'file={o.disk},format=raw,if=none,id=d,snapshot=on,cache=unsafe,aio=threads', '-device', 'virtio-blk-pci,drive=d', '-netdev', 'user,id=n', '-device', 'virtio-net-pci,netdev=n']
        if not own:
            c += ['-kernel', o.kernel, '-append', f'root=/dev/vda rw console=ttyS0 init=/parity/linux-init mitigations={"off" if o.system == "linux-bare" else "auto"} panic=5 quiet']
            if o.initrd: c += ['-initrd', o.initrd]
        else: c += ['-cdrom', o.iso, '-boot', 'd']
        s.q = subprocess.Popen(c, stdin=subprocess.DEVNULL); s.buf = b''
        for _ in range(200):
            try: s.s = socket.create_connection(('127.0.0.1', o.port)); break
            except OSError: time.sleep(0.1)
        s.s.settimeout(0.5)
    def more(s):
        try: d = s.s.recv(65536)
        except socket.timeout: return s.q.poll() is None
        except OSError: return False
        if not d: return False
        s.buf += d; log.write(d); log.flush(); return True
    def wait(s, what, t=240):
        e = time.time() + t; what = what.encode()
        while time.time() < e:
            i = s.buf.find(what)
            if i >= 0: s.buf = s.buf[i + len(what):]; return True
            if not s.more(): break
        return False
    def send(s, t):
        for ch in t + '\r': s.s.sendall(ch.encode()); time.sleep(0.002)
    def end(s):
        s.q.kill(); s.q.wait(); s.s.close()

def start():
    for _ in range(3):
        v = VM(); v.t0 = time.time()
        if not own:
            if v.wait('LINUX-READY') and v.wait('#'): v.send('mkdir -p /root; cd /'); return v
        elif v.wait('login:'):
            v.send('root')
            if v.wait('assword:', 30):
                v.send('freetnu')
                if v.wait('#', 60):
                    v.send('dmesg -n 1 2>/dev/null; mount -t ext4 /dev/vda /mnt && for d in dev sys; do mount --rbind /$d /mnt/$d; done; mount -t proc proc /mnt/proc; mount -t tmpfs t /mnt/tmp; mount -t tmpfs t /mnt/run; echo MOUNT-"ED"')
                    if v.wait('MOUNT-ED', 60):
                        # (the disk becomes the root of a namespace of its own, as it is with Linux: in a chroot some calls are refused by both)
                        v.send('export L="/mnt/lib64/ld-linux-x86-64.so.2 --library-path /mnt/usr/lib/x86_64-linux-gnu"; $L /mnt/usr/bin/unshare -m $L /mnt/usr/bin/bash -c "cd /mnt; mkdir -p .old; $L /mnt/usr/sbin/pivot_root . .old; echo PIVOT-ED; exec /bin/bash"')
                        v.wait('\nPIVOT-ED', 60); v.wait('#', 30)
                        v.send('cd /; umount -l /.old; PS1="# "; echo IN-"SIDE"')
                    if v.wait('IN-SIDE', 60): return v
        v.end()
    sys.exit('the system does not start')

if o.bench:
    v = start(); r = {}
    cpu = {l.split(':')[0].strip(): l.split(':', 1)[1].strip() for l in open('/proc/cpuinfo') if ':' in l} if os.path.exists('/proc/cpuinfo') else {}
    about = {'cpu': cpu.get('model name', '?'), 'bugs': cpu.get('bugs', ''), 'kvm': kvm[0] == '-enable-kvm'}
    v.buf = b''; v.send('cd /sys/devices/system/cpu/vulnerabilities; grep . *; cd /; echo @"V"'); e = time.time() + 30
    while b'\n@V' not in v.buf and time.time() < e and v.more(): pass
    about['says'] = re.findall(r'([a-z_0-9]+:(?!Not affected)(?:Mitigation|Vulnerable|KVM).*?)\r?\n', re.sub(r'\x1b\[[0-9;?]*[a-zA-Z]', '', v.buf.decode(errors='replace')))
    json.dump(about, open(f'{o.out}/about-{o.system}.json', 'w'), indent=1); v.send('bash /parity/bench.sh')
    while time.time() < t_end and v.more():
        for m in re.finditer(rb'@B (\S+) ([\d.]+) (\S+)\r?\n', v.buf): r[m[1].decode()] = [float(m[2]), m[3].decode()]
        if b'@END' in v.buf: break
    v.end(); json.dump(r, open(f'{o.out}/bench-{o.system}.json', 'w'), indent=1); print(len(r), 'numbers'); sys.exit(0)

env = f'ONLY={o.only!r} ' if o.only else ''
if o.verbose: env += 'V=1 LINES_=40 '
v = start(); v.send(env + 'bash /parity/run.sh count'); v.wait('@COUNT '); time.sleep(1); v.more(); n = int(re.match(rb'\d+', v.buf)[0])
k, of = map(int, o.shard.split('/')); at, last = k, n
if o.first: at, of, last = o.first, 1, o.last or o.first
res, why = {}, {}
while at <= last and time.time() < t_end:
    v.buf = b''; v.send(env + f'STEP={of} bash /parity/run.sh {at} {last}'); now, name, quiet, ended = at, '?', time.time(), False
    while time.time() < t_end:
        size = len(v.buf); alive = v.more()
        while b'\n' in v.buf:
            l, v.buf = v.buf.split(b'\n', 1); l = l.decode(errors='replace').strip()
            m = re.search(r'@S (\d+) (\S+)$', l)
            if m: now, name = int(m[1]), m[2]; quiet = time.time()
            m = re.search(r'@R (\d+) (\S+) (\w+) (\d+) (\d+) (\d+) (\d+) (\d+)', l)
            if m: res[m[2]] = [m[3], *map(int, m.groups()[3:])]; now = int(m[1]) + of; name = '?'; quiet = time.time()
            m = re.search(r'@L (\S+) (.*)', l)
            if m: why.setdefault(m[1], []).append(m[2])
            if '@END' in l and 'echo' not in l: ended = True
        if ended or not alive or time.time() - quiet > o.quiet: break
    if ended: break
    if time.time() >= t_end: break
    if name != '?': res[name] = ['crash', int(time.time() - quiet), 0, 0, 0, 0]; now += of; print('crash:', name, flush=True)
    log.write(f'\n\n===== stopped at {name} =====\n\n'.encode()); at = now
    json.dump({'results': res, 'why': why}, open(f'{o.out}/ltp-{o.system}-{k}.json', 'w'), indent=0)
    v.end(); v = start()
v.end(); json.dump({'results': res, 'why': why}, open(f'{o.out}/ltp-{o.system}-{k}.json', 'w'), indent=0)
c = {}
for r in res.values(): c[r[0]] = c.get(r[0], 0) + 1
print(c)
