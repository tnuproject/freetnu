//! eBPF: small programs user space gives the kernel, and maps they share with
//! it. Two kinds have a use here: what decides which devices the tasks of a
//! control group may open or make (container engines), and the filter of a
//! socket. Any of them can be tried with BPF_PROG_TEST_RUN.
//!
//! Programs are interpreted, and never see an address of the kernel: a
//! pointer is a number that names a region (the stack, the context, a map's
//! value) and a place in it, and every access is looked up and checked when
//! it happens. So nothing has to be proved about a program before it runs;
//! one that goes wrong, or on for too long, ends with the answer 0 (no).
use crate::fs::devfile::{self, DevFile};
use crate::proc;
use crate::syscall::*;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use spin::Mutex;

const ENOTSUPP: i64 = -524;
const EEXIST: i64 = -17;

#[derive(Clone, Copy)]
struct Insn { code: u8, regs: u8, off: i16, imm: i32 }
impl Insn {
    fn dst(&self) -> usize { (self.regs & 15) as usize }
    fn src(&self) -> usize { (self.regs >> 4) as usize }
}

pub const SOCKET_FILTER: u32 = 1;
const CGROUP_SKB: u32 = 8;
const CGROUP_DEVICE: u32 = 15;
/// attach type of the last
const AT_DEVICE: u32 = 6;

pub struct Prog { pub kind: u32, pub id: u32, name: [u8; 16], insns: Vec<Insn>, maps: Vec<Arc<Map>>, uid: u32 }

type Value = Arc<Mutex<Vec<u8>>>;
enum Data { Array(Value), Hash(BTreeMap<Vec<u8>, Value>) }
const ARRAY: u32 = 2;
const HASH: u32 = 1;
const LRU_HASH: u32 = 9;
pub struct Map { kind: u32, id: u32, name: [u8; 16], key: usize, value: usize, most: usize, flags: u32, data: Mutex<Data> }

static NEXT: AtomicU32 = AtomicU32::new(1);
static PROGS: Mutex<BTreeMap<u32, Weak<Prog>>> = Mutex::new(BTreeMap::new());
static MAPS: Mutex<BTreeMap<u32, Weak<Map>>> = Mutex::new(BTreeMap::new());

impl Map {
    /// The value of a key, and where in that memory it begins.
    fn find(&self, key: &[u8]) -> Option<(Value, usize)> {
        match &*self.data.lock() {
            Data::Array(v) => { let i = u32::from_le_bytes(key.try_into().ok()?) as usize; (i < self.most).then(|| (v.clone(), i * self.value)) }
            Data::Hash(m) => m.get(key).map(|v| (v.clone(), 0)),
        }
    }
    /// `flags`: 0 any, 1 only new, 2 only there already
    fn set(&self, key: &[u8], value: &[u8], flags: u64) -> i64 {
        if flags & !3 != 0 || flags == 3 { return EINVAL; }
        if let Some((v, at)) = self.find(key) {
            if flags == 1 { return EEXIST; }
            v.lock()[at..at + self.value].copy_from_slice(value);
            return 0;
        }
        let Data::Hash(m) = &mut *self.data.lock() else { return E2BIG };
        if flags == 2 { return ENOENT; }
        if m.len() >= self.most { if self.kind == LRU_HASH { m.pop_first(); } else { return E2BIG; } }
        m.insert(key.to_vec(), Arc::new(Mutex::new(value.to_vec())));
        0
    }
    fn remove(&self, key: &[u8]) -> i64 { match &mut *self.data.lock() { Data::Array(_) => EINVAL, Data::Hash(m) => if m.remove(key).is_some() { 0 } else { ENOENT } } }
    fn next(&self, key: Option<&[u8]>) -> Option<Vec<u8>> {
        match &*self.data.lock() {
            Data::Array(_) => {
                let i = key.and_then(|k| k.try_into().ok()).map_or(0, |k| u32::from_le_bytes(k).wrapping_add(1));
                ((i as usize) < self.most).then(|| i.to_le_bytes().to_vec())
            }
            Data::Hash(m) => match key {
                Some(k) if m.contains_key(k) => m.range::<[u8], _>((core::ops::Bound::Excluded(k), core::ops::Bound::Unbounded)).next().map(|x| x.0.clone()),
                _ => m.keys().next().cloned(),
            },
        }
    }
}

// ------------------------------------------------------------ is it a program?

fn known_helper(n: i32) -> bool { matches!(n, 1 | 2 | 3 | 5 | 6 | 7 | 8 | 14 | 15 | 16 | 26 | 80 | 125) }

/// Every instruction one there is, every jump to one, no way past the end.
fn valid(p: &[Insn]) -> bool {
    let n = p.len();
    let mut second = vec![false; n];
    let mut i = 0;
    while i < n { if p[i].code == 0x18 { if i + 1 >= n || p[i + 1].code != 0 || p[i + 1].regs != 0 || p[i + 1].off != 0 { return false; } second[i + 1] = true; i += 1; } i += 1; }
    let to = |i: usize, off: i64| { let t = i as i64 + 1 + off; t >= 0 && (t as usize) < n && !second[t as usize] };
    for (i, x) in p.iter().enumerate() {
        if second[i] { continue; }
        if x.dst() > 10 || x.code != 0x18 && x.code != 0x85 && x.src() > 10 { return false; }
        let (class, op) = (x.code & 7, x.code & 0xf0);
        let (good, writes) = match class {
            0 => (x.code == 0x18 && matches!(x.src(), 0 | 1 | 2) || matches!(x.code, 0x20 | 0x28 | 0x30 | 0x40 | 0x48 | 0x50), x.code == 0x18),
            1 => (matches!(x.code & 0xe0, 0x60) || x.code & 0xe0 == 0x80 && x.code != 0x99, true),
            2 => (x.code & 0xe0 == 0x60, false),
            3 => (x.code & 0xe0 == 0x60 || matches!(x.code, 0xc3 | 0xdb) && matches!(x.imm, 0 | 1 | 0x40 | 0x41 | 0x50 | 0x51 | 0xa0 | 0xa1 | 0xe1 | 0xf1), false),
            4 | 7 => (match op {
                0x30 | 0x90 => (x.code & 8 != 0 || x.imm != 0) && matches!(x.off, 0 | 1),
                0x60 | 0x70 | 0xc0 => x.code & 8 != 0 || (0..if class == 7 { 64 } else { 32 }).contains(&x.imm),
                0xb0 => x.off == 0 || x.code & 8 != 0 && (matches!(x.off, 8 | 16) || x.off == 32 && class == 7),
                0xd0 => matches!(x.imm, 16 | 32 | 64) && (class == 4 || x.code & 8 == 0),
                0x80 => x.code & 8 == 0,
                0x00 | 0x10 | 0x20 | 0x40 | 0x50 | 0xa0 => true,
                _ => false,
            }, true),
            5 => (match op {
                0x00 => x.code == 5 && to(i, x.off as i64),
                0x80 => x.code == 0x85 && match x.src() { 0 => known_helper(x.imm), 1 => to(i, x.imm as i64), _ => false },
                0x90 => x.code == 0x95,
                0xe0 | 0xf0 => false,
                _ => to(i, x.off as i64),
            }, false),
            _ => (match op { 0x00 => x.code == 6 && to(i, x.imm as i64), 0x80 | 0x90 | 0xe0 | 0xf0 => false, _ => to(i, x.off as i64) }, false),
        };
        if !good || writes && x.dst() == 10 { return false; }
        // what follows, unless it never goes on
        if !matches!(x.code, 0x05 | 0x06 | 0x95) && i + if x.code == 0x18 { 2 } else { 1 } >= n { return false; }
    }
    n > 0
}

// ------------------------------------------------------------ running

/// Regions a pointer can name (its upper 4 bits); then 28 bits which one, and
/// 32 bits the place.
const STACK: u64 = 1;
const CTX: u64 = 2;
const VALUE: u64 = 3;
const MAP: u64 = 4;
const PACKET: u64 = 5;
const FRAMES: usize = 8;
const FRAME: usize = 512;
/// (Linux verifies up to a million; a loop here holds the kernel lock)
const STEPS: u32 = 200_000;

struct Run<'a> { prog: &'a Prog, ctx: &'a mut [u8], writable: bool, packet: &'a [u8], stack: Vec<u8>, values: Vec<(Value, usize, usize)> }

fn name(region: u64, which: usize, at: u64) -> u64 { region << 60 | (which as u64) << 32 | at }
fn num(b: &[u8]) -> u64 { let mut x = [0u8; 8]; x[..b.len()].copy_from_slice(b); u64::from_le_bytes(x) }

impl Run<'_> {
    fn read(&self, p: u64, out: &mut [u8]) -> Option<()> {
        let (which, at) = ((p >> 32) as usize & 0xfff_ffff, p as u32 as usize);
        let end = at.checked_add(out.len())?;
        match p >> 60 {
            STACK if which == 0 => out.copy_from_slice(self.stack.get(at..end)?),
            CTX if which == 0 => out.copy_from_slice(self.ctx.get(at..end)?),
            PACKET if which == 0 => out.copy_from_slice(self.packet.get(at..end)?),
            VALUE => { let (v, from, len) = self.values.get(which)?; if end > *len { return None; } out.copy_from_slice(v.lock().get(from + at..from + end)?) }
            _ => return None,
        }
        Some(())
    }
    fn write(&mut self, p: u64, data: &[u8]) -> Option<()> {
        let (which, at) = ((p >> 32) as usize & 0xfff_ffff, p as u32 as usize);
        let end = at.checked_add(data.len())?;
        match p >> 60 {
            STACK if which == 0 => self.stack.get_mut(at..end)?.copy_from_slice(data),
            CTX if which == 0 && self.writable => self.ctx.get_mut(at..end)?.copy_from_slice(data),
            VALUE => { let (v, from, len) = self.values.get(which)?; if end > *len { return None; } v.lock().get_mut(from + at..from + end)?.copy_from_slice(data) }
            _ => return None,
        }
        Some(())
    }
    fn load(&self, p: u64, size: usize) -> Option<u64> { let mut b = [0u8; 8]; self.read(p, &mut b[..size])?; Some(u64::from_le_bytes(b)) }
    fn bytes(&self, p: u64, len: usize) -> Option<Vec<u8>> { let mut v = vec![0; len]; self.read(p, &mut v)?; Some(v) }
    fn map(&self, p: u64) -> Option<Arc<Map>> { if p >> 60 != MAP { return None; } self.prog.maps.get(p as u32 as usize).cloned() }

    fn helper(&mut self, n: i32, r: &[u64; 11]) -> Option<u64> {
        let now = || crate::arch::pit::uptime_us() * 1000;
        Some(match n {
            1 => {
                let m = self.map(r[1])?;
                let k = self.bytes(r[2], m.key)?;
                match m.find(&k) { None => 0, Some((v, at)) => { if self.values.len() > 4096 { return None; } self.values.push((v, at, m.value)); name(VALUE, self.values.len() - 1, 0) } }
            }
            2 => { let m = self.map(r[1])?; let (k, v) = (self.bytes(r[2], m.key)?, self.bytes(r[3], m.value)?); m.set(&k, &v, r[4]) as u64 }
            3 => { let m = self.map(r[1])?; let k = self.bytes(r[2], m.key)?; m.remove(&k) as u64 }
            5 | 125 => now(),
            // (printed nowhere)
            6 => r[2],
            7 => { let mut b = [0u8; 4]; crate::rng::random_bytes(&mut b); num(&b) }
            8 => crate::arch::smp::id() as u64,
            14 => proc::with_current(|p| (p.tgid as u64) << 32 | p.pid as u64),
            15 => proc::with_current(|p| (p.rgid as u64) << 32 | p.ruid as u64),
            16 => {
                let mut b = vec![0u8; (r[2] as usize).min(4096)];
                if !b.is_empty() { let c = proc::with_current(|p| p.name.clone()); let n = c.len().min(b.len() - 1).min(15); b[..n].copy_from_slice(&c.as_bytes()[..n]); }
                self.write(r[1], &b)?; 0
            }
            26 => {
                let len = r[4] as usize; if len > 65536 { return None; }
                match (r[2] as usize).checked_add(len).and_then(|e| self.packet.get(r[2] as usize..e)).map(|b| b.to_vec()) { Some(b) => { self.write(r[3], &b)?; 0 } None => { self.write(r[3], &vec![0; len])?; EFAULT as u64 } }
            }
            80 => proc::with_current(|p| p.cgroup) as u64 + 1,
            _ => return None,
        })
    }

    fn go(&mut self) -> Option<u64> {
        let p = &self.prog.insns;
        let mut r = [0u64; 11];
        r[1] = name(CTX, 0, 0);
        r[10] = name(STACK, 0, FRAME as u64);
        let mut calls: Vec<(usize, [u64; 4])> = Vec::new();
        let mut pc = 0;
        for _ in 0..STEPS {
            let i = *p.get(pc)?;
            pc += 1;
            let (d, s) = (i.dst(), i.src());
            let k = i.imm as i64 as u64;
            let size = [4, 2, 1, 8][(i.code >> 3 & 3) as usize];
            match i.code & 7 {
                0 if i.code == 0x18 => {
                    let hi = p.get(pc)?.imm as u32 as u64;
                    pc += 1;
                    r[d] = match s { 0 => hi << 32 | i.imm as u32 as u64, 1 => name(MAP, 0, k),
                        // the value of an array of one, and a place in it
                        _ => { let (v, at) = self.prog.maps.get(i.imm as usize)?.find(&[0; 4])?; let len = self.prog.maps[i.imm as usize].value; self.values.push((v, at, len)); name(VALUE, self.values.len() - 1, hi) } };
                }
                0 => {
                    // of the packet, in network order; past its end the program is over
                    let at = (i.imm as u32 as u64).checked_add(if i.code & 0xe0 == 0x40 { r[s] as u32 as u64 } else { 0 })? as usize;
                    let Some(b) = self.packet.get(at..at + size) else { return Some(0) };
                    r[0] = b.iter().fold(0, |a, x| a << 8 | *x as u64);
                }
                1 => {
                    let v = self.load(r[s].wrapping_add(i.off as i64 as u64), size)?;
                    let sh = 64 - 8 * size as u32;
                    r[d] = if i.code & 0xe0 == 0x80 { ((v << sh) as i64 >> sh) as u64 } else { v };
                }
                2 => self.write(r[d].wrapping_add(i.off as i64 as u64), &k.to_le_bytes()[..size])?,
                3 if i.code & 0xe0 == 0x60 => self.write(r[d].wrapping_add(i.off as i64 as u64), &r[s].to_le_bytes()[..size])?,
                3 => {
                    // atomic by itself: the kernel lock is held
                    let at = r[d].wrapping_add(i.off as i64 as u64);
                    let was = self.load(at, size)?;
                    let cut = if size == 4 { u32::MAX as u64 } else { u64::MAX };
                    let new = match i.imm & 0xfe { 0 => was.wrapping_add(r[s]), 0x40 => was | r[s], 0x50 => was & r[s], 0xa0 => was ^ r[s], 0xe0 => r[s], _ => if was == r[0] & cut { r[s] } else { was } };
                    self.write(at, &new.to_le_bytes()[..size])?;
                    if i.imm == 0xf1 { r[0] = was; } else if i.imm & 1 != 0 { r[s] = was; }
                }
                c @ (4 | 7) => {
                    let wide = c == 7;
                    let b = if i.code & 8 != 0 { r[s] } else { k };
                    let (a, b) = if wide { (r[d], b) } else { (r[d] as u32 as u64, b as u32 as u64) };
                    let sh = b as u32 & if wide { 63 } else { 31 };
                    let (sa, sb) = if wide { (a as i64, b as i64) } else { (a as i32 as i64, b as i32 as i64) };
                    let v = match i.code & 0xf0 {
                        0x00 => a.wrapping_add(b), 0x10 => a.wrapping_sub(b), 0x20 => a.wrapping_mul(b),
                        0x30 if i.off == 1 => if sb == 0 { 0 } else { sa.wrapping_div(sb) as u64 },
                        0x30 => a.checked_div(b).unwrap_or(0),
                        0x40 => a | b, 0x50 => a & b, 0x60 => a << sh, 0x70 => a >> sh, 0x80 => (a as i64).wrapping_neg() as u64,
                        0x90 if i.off == 1 => if sb == 0 { a } else { sa.wrapping_rem(sb) as u64 },
                        0x90 => a.checked_rem(b).unwrap_or(a),
                        0xa0 => a ^ b,
                        0xb0 => match i.off { 8 => b as i8 as i64 as u64, 16 => b as i16 as i64 as u64, 32 => b as i32 as i64 as u64, _ => b },
                        0xc0 => (sa >> sh) as u64,
                        // byte order: to little (no change), to big, or swapped
                        _ => { let a = r[d]; let swap = wide || i.code & 8 != 0; match (i.imm, swap) { (16, true) => (a as u16).swap_bytes() as u64, (32, true) => (a as u32).swap_bytes() as u64, (_, true) => a.swap_bytes(), (16, _) => a as u16 as u64, (32, _) => a as u32 as u64, _ => a } }
                    };
                    r[d] = if wide || i.code & 0xf0 == 0xd0 { v } else { v as u32 as u64 };
                }
                c => {
                    let op = i.code & 0xf0;
                    if op == 0x00 { pc = (pc as i64 + if c == 5 { i.off as i64 } else { i.imm as i64 }) as usize; continue; }
                    if op == 0x80 {
                        if s == 0 { r[0] = self.helper(i.imm, &r)?; continue; }
                        if calls.len() + 1 >= FRAMES { return None; }
                        calls.push((pc, [r[6], r[7], r[8], r[9]]));
                        r[10] += FRAME as u64;
                        pc = (pc as i64 + i.imm as i64) as usize;
                        continue;
                    }
                    if op == 0x90 {
                        let Some((back, kept)) = calls.pop() else { return Some(r[0]) };
                        r[6..10].copy_from_slice(&kept);
                        r[10] -= FRAME as u64;
                        pc = back;
                        continue;
                    }
                    let b = if i.code & 8 != 0 { r[s] } else { k };
                    let (a, b, sa, sb) = if c == 5 { (r[d], b, r[d] as i64, b as i64) } else { (r[d] as u32 as u64, b as u32 as u64, r[d] as i32 as i64, b as i32 as i64) };
                    if match op { 0x10 => a == b, 0x20 => a > b, 0x30 => a >= b, 0x40 => a & b != 0, 0x50 => a != b, 0x60 => sa > sb, 0x70 => sa >= sb, 0xa0 => a < b, 0xb0 => a <= b, 0xc0 => sa < sb, _ => sa <= sb } { pc = (pc as i64 + i.off as i64) as usize; }
                }
            }
        }
        None
    }
}

impl Prog {
    fn run(&self, ctx: &mut [u8], writable: bool, packet: &[u8]) -> u32 {
        Run { prog: self, ctx, writable, packet, stack: vec![0; FRAME * FRAMES], values: Vec::new() }.go().unwrap_or(0) as u32
    }
    /// How much of a packet a socket keeps (0: nothing).
    pub fn filter(&self, packet: &[u8], protocol: u16, ifindex: u32) -> u32 {
        // struct __sk_buff
        let mut c = [0u8; 192];
        c[0..4].copy_from_slice(&(packet.len() as u32).to_le_bytes());
        c[16..20].copy_from_slice(&(protocol.to_be() as u32).to_le_bytes());
        c[40..44].copy_from_slice(&ifindex.to_le_bytes());
        self.run(&mut c, false, packet)
    }
    /// May a device be used? `access`: 1 mknod, 2 read, 4 write.
    pub fn device(&self, block: bool, access: u32, rdev: u64) -> bool {
        let mut c = [0u8; 12];
        c[0..4].copy_from_slice(&(access << 16 | if block { 1 } else { 2 }).to_le_bytes());
        let (major, minor) = crate::drivers::block::split(rdev);
        c[4..8].copy_from_slice(&(major as u32).to_le_bytes());
        c[8..12].copy_from_slice(&(minor as u32).to_le_bytes());
        self.run(&mut c, false, &[]) != 0
    }
}

// ------------------------------------------------------------ filters of sockets

/// A classic program: (code, jump if true, jump if false, constant).
type Old = (u16, u8, u8, u32);
/// What a socket keeps of the packets for it (SO_ATTACH_FILTER, SO_ATTACH_BPF).
pub enum Filter { Classic(Vec<Old>), Prog(Arc<Prog>) }

impl Filter {
    /// `v`: struct sock_fprog
    pub fn classic(v: &[u8]) -> Result<Filter, i64> {
        if v.len() < 16 { return Err(EINVAL); }
        let n = u16::from_le_bytes([v[0], v[1]]) as usize;
        if n == 0 || n > 4096 { return Err(EINVAL); }
        let p: Vec<Old> = uslice(u64::from_le_bytes(v[8..16].try_into().unwrap()), n * 8)?.chunks_exact(8)
            .map(|b| (u16::from_le_bytes([b[0], b[1]]), b[2], b[3], u32::from_le_bytes([b[4], b[5], b[6], b[7]]))).collect();
        let good = p[n - 1].0 & 7 == 6 && p.iter().enumerate().all(|(i, &(c, t, f, k))| match c {
            0x20 | 0x28 | 0x30 | 0x40 | 0x48 | 0x50 | 0xb1 | 0x00 | 0x01 | 0x80 | 0x81 | 0x06 | 0x16 | 0x07 | 0x87 => true,
            0x60 | 0x61 | 0x02 | 0x03 => k < 16,
            0x34 | 0x94 => k != 0,
            0x64 | 0x74 => k < 32,
            0x04 | 0x14 | 0x24 | 0x44 | 0x54 | 0xa4 | 0x0c | 0x1c | 0x2c | 0x3c | 0x4c | 0x5c | 0x6c | 0x7c | 0x9c | 0xac | 0x84 => true,
            0x05 => (k as usize) < n - i - 1,
            0x15 | 0x25 | 0x35 | 0x45 | 0x1d | 0x2d | 0x3d | 0x4d => (t.max(f) as usize) < n - i - 1,
            _ => false,
        });
        if good { Ok(Filter::Classic(p)) } else { Err(EINVAL) }
    }
    /// How many bytes of a packet the socket gets (0: not for it).
    pub fn keep(&self, d: &[u8], protocol: u16, ifindex: u32) -> usize {
        let p = match self { Filter::Classic(p) => p, Filter::Prog(p) => return p.filter(d, protocol, ifindex) as usize };
        let (mut a, mut x, mut m) = (0u32, 0u32, [0u32; 16]);
        let get = |at: u32, n: usize| -> Option<u32> {
            // what is not in the packet: protocol, type, interface
            if at >= 0xffff_f000 { return match at - 0xffff_f000 { 0 => Some(protocol as u32), 4 => Some(0), 8 => Some(ifindex), 36 => Some(crate::arch::smp::id() as u32), _ => None }; }
            d.get(at as usize..(at as usize).checked_add(n)?).map(|b| b.iter().fold(0, |v, x| v << 8 | *x as u32))
        };
        let mut pc = 0;
        // (jumps only go forward, and the last instruction returns)
        while let Some(&(c, t, f, k)) = p.get(pc) {
            pc += 1;
            let mut jump = |yes: bool| pc += if yes { t } else { f } as usize;
            macro_rules! load { ($at:expr, $n:expr) => { match get($at, $n) { Some(v) => v, None => return 0 } } }
            match c {
                0x20 => a = load!(k, 4), 0x28 => a = load!(k, 2), 0x30 => a = load!(k, 1),
                0x40 => a = load!(x.wrapping_add(k), 4), 0x48 => a = load!(x.wrapping_add(k), 2), 0x50 => a = load!(x.wrapping_add(k), 1),
                0xb1 => x = (load!(k, 1) & 15) * 4,
                0x00 => a = k, 0x01 => x = k, 0x80 => a = d.len() as u32, 0x81 => x = d.len() as u32,
                0x60 => a = m[k as usize & 15], 0x61 => x = m[k as usize & 15], 0x02 => m[k as usize & 15] = a, 0x03 => m[k as usize & 15] = x,
                0x04 => a = a.wrapping_add(k), 0x0c => a = a.wrapping_add(x), 0x14 => a = a.wrapping_sub(k), 0x1c => a = a.wrapping_sub(x),
                0x24 => a = a.wrapping_mul(k), 0x2c => a = a.wrapping_mul(x),
                0x34 => a = a.checked_div(k).unwrap_or(0), 0x3c => match a.checked_div(x) { Some(v) => a = v, None => return 0 },
                0x94 => a = a.checked_rem(k).unwrap_or(0), 0x9c => match a.checked_rem(x) { Some(v) => a = v, None => return 0 },
                0x44 => a |= k, 0x4c => a |= x, 0x54 => a &= k, 0x5c => a &= x, 0xa4 => a ^= k, 0xac => a ^= x,
                0x64 => a = a.checked_shl(k).unwrap_or(0), 0x6c => a = a.checked_shl(x).unwrap_or(0),
                0x74 => a = a.checked_shr(k).unwrap_or(0), 0x7c => a = a.checked_shr(x).unwrap_or(0),
                0x84 => a = a.wrapping_neg(), 0x07 => x = a, 0x87 => a = x,
                0x05 => pc += k as usize,
                0x15 => jump(a == k), 0x25 => jump(a > k), 0x35 => jump(a >= k), 0x45 => jump(a & k != 0),
                0x1d => jump(a == x), 0x2d => jump(a > x), 0x3d => jump(a >= x), 0x4d => jump(a & x != 0),
                0x06 => return k as usize, 0x16 => return a as usize,
                _ => return 0,
            }
        }
        0
    }
}

// ------------------------------------------------------------ bpf(2)

struct ProgFile(Arc<Prog>);
struct MapFile(Arc<Map>);
impl DevFile for ProgFile { fn label(&self) -> String { String::from("anon_inode:bpf-prog") } fn bpf_prog(&self) -> Option<Arc<Prog>> { Some(self.0.clone()) } }
impl DevFile for MapFile { fn label(&self) -> String { String::from("anon_inode:bpf-map") } fn bpf_map(&self) -> Option<Arc<Map>> { Some(self.0.clone()) } }

pub fn prog(fd: u32) -> Result<Arc<Prog>, i64> { get_fd(fd as u64)?; devfile::get(fd as u64).and_then(|d| d.bpf_prog()).ok_or(EINVAL) }
fn map(fd: u32) -> Result<Arc<Map>, i64> { get_fd(fd as u64)?; devfile::get(fd as u64).and_then(|d| d.bpf_map()).ok_or(EINVAL) }
const RDWR_CLOEXEC: u32 = crate::fs::file::O_RDWR | crate::fs::file::O_CLOEXEC;

fn copy_out(at: u64, b: &[u8]) -> Result<(), i64> { uslice_mut(at, b.len())?.copy_from_slice(b); Ok(()) }

fn load(a: &[u8; 128]) -> Result<i64, i64> {
    let w = |o: usize| u32::from_le_bytes(a[o..o + 4].try_into().unwrap());
    let q = |o: usize| u64::from_le_bytes(a[o..o + 8].try_into().unwrap());
    let (kind, n) = (w(0), w(4) as usize);
    if n == 0 || n > 65536 { return Err(E2BIG); }
    if !matches!(kind, SOCKET_FILTER | CGROUP_SKB | CGROUP_DEVICE) { return Err(EINVAL); }
    let raw = uslice(q(8), n * 8)?;
    let mut insns: Vec<Insn> = raw.chunks_exact(8).map(|b| Insn { code: b[0], regs: b[1], off: i16::from_le_bytes([b[2], b[3]]), imm: i32::from_le_bytes([b[4], b[5], b[6], b[7]]) }).collect();
    let mut maps: Vec<Arc<Map>> = Vec::new();
    let good = valid(&insns);
    if good {
        let mut i = 0;
        while i < n {
            if insns[i].code == 0x18 {
                if insns[i].src() != 0 {
                    let m = map(insns[i].imm as u32)?;
                    if insns[i].src() == 2 && m.kind != ARRAY { return Err(EINVAL); }
                    let at = match maps.iter().position(|x| Arc::ptr_eq(x, &m)) { Some(p) => p, None => { if maps.len() >= 64 { return Err(E2BIG); } maps.push(m); maps.len() - 1 } };
                    insns[i].imm = at as i32;
                }
                i += 1;
            }
            i += 1;
        }
    }
    // what the verifier has to say
    let (size, buf) = (w(28) as usize, q(32));
    if w(24) != 0 && buf != 0 && size != 0 {
        let t: &[u8] = if good { b"\0" } else { b"not a valid program\n\0" };
        copy_out(buf, &t[..t.len().min(size)])?;
    }
    if !good { return Err(EINVAL); }
    let id = NEXT.fetch_add(1, Relaxed);
    let p = Arc::new(Prog { kind, id, name: a[48..64].try_into().unwrap(), insns, maps, uid: proc::with_current(|p| p.uid) });
    let mut all = PROGS.lock();
    all.retain(|_, w| w.strong_count() > 0);
    all.insert(id, Arc::downgrade(&p));
    drop(all);
    Ok(devfile::install(Arc::new(ProgFile(p)), RDWR_CLOEXEC))
}

fn create(a: &[u8; 128]) -> Result<i64, i64> {
    let w = |o: usize| u32::from_le_bytes(a[o..o + 4].try_into().unwrap());
    let (kind, key, value, most, flags) = (w(0), w(4) as usize, w(8) as usize, w(12) as usize, w(16));
    // (BPF_F_NO_PREALLOC and the access flags change nothing here)
    if !matches!(kind, HASH | ARRAY | LRU_HASH) || flags & !(1 | 8 | 0x10 | 0x80 | 0x100) != 0 { return Err(EINVAL); }
    if key == 0 || key > 512 || value == 0 || value > 1 << 20 || most == 0 || kind == ARRAY && key != 4 { return Err(EINVAL); }
    let bytes = value.checked_mul(most).ok_or(E2BIG)?;
    if bytes > 16 << 20 || most > 1 << 20 { return Err(E2BIG); }
    let data = if kind == ARRAY { Data::Array(Arc::new(Mutex::new(vec![0; bytes]))) } else { Data::Hash(BTreeMap::new()) };
    let id = NEXT.fetch_add(1, Relaxed);
    let m = Arc::new(Map { kind, id, name: a[28..44].try_into().unwrap(), key, value, most, flags, data: Mutex::new(data) });
    let mut all = MAPS.lock();
    all.retain(|_, w| w.strong_count() > 0);
    all.insert(id, Arc::downgrade(&m));
    drop(all);
    Ok(devfile::install(Arc::new(MapFile(m)), RDWR_CLOEXEC))
}

/// The group behind a descriptor of its directory.
fn group(fd: u32) -> Result<u16, i64> {
    let f = get_fd_path(fd as u64)?;
    crate::fs::file::node_of(&f).and_then(|n| crate::cgroup::group_of(&n)).ok_or(EBADF)
}

fn call(cmd: u32, at: u64, size: u64) -> Result<i64, i64> {
    let mut a = [0u8; 128];
    let given = uslice(at, (size as usize).min(4096))?.to_vec();
    if size > 4096 || given.len() > 128 && given[128..].iter().any(|x| *x != 0) { return Err(E2BIG); }
    let n = given.len().min(128);
    a[..n].copy_from_slice(&given[..n]);
    let w = |o: usize| u32::from_le_bytes(a[o..o + 4].try_into().unwrap());
    let q = |o: usize| u64::from_le_bytes(a[o..o + 8].try_into().unwrap());
    match cmd {
        0 => create(&a),
        // look up, change, delete an element; the next key
        1..=4 => {
            let m = map(w(0))?;
            let key = if cmd == 4 && q(8) == 0 { None } else { Some(uslice(q(8), m.key)?.to_vec()) };
            match cmd {
                1 => { let (v, from) = m.find(key.as_ref().unwrap()).ok_or(ENOENT)?; let b = v.lock()[from..from + m.value].to_vec(); copy_out(q(16), &b)?; Ok(0) }
                2 => { let v = uslice(q(16), m.value)?.to_vec(); let r = m.set(key.as_ref().unwrap(), &v, q(24)); if r < 0 { Err(r) } else { Ok(0) } }
                3 => { let r = m.remove(key.as_ref().unwrap()); if r < 0 { Err(r) } else { Ok(0) } }
                _ => { let k = m.next(key.as_deref()).ok_or(ENOENT)?; copy_out(q(16), &k)?; Ok(0) }
            }
        }
        5 => load(&a),
        8 | 9 => {
            if w(8) != AT_DEVICE { return Err(EINVAL); }
            let g = group(w(0))?;
            let flags = w(12);
            let p = if cmd == 8 || w(4) != 0 { Some(prog(w(4))?) } else { None };
            if p.as_ref().is_some_and(|p| p.kind != CGROUP_DEVICE) { return Err(EINVAL); }
            if cmd == 9 { return crate::cgroup::detach(g, p.map(|p| p.id)).map(|_| 0); }
            if flags & !7 != 0 || flags & 3 == 3 { return Err(EINVAL); }
            let old = if flags & 4 != 0 { Some(prog(w(16))?.id) } else { None };
            crate::cgroup::attach(g, p.unwrap(), flags & 2 != 0, old).map(|_| 0)
        }
        10 => {
            let p = prog(w(0))?;
            let (len, clen) = (w(8) as usize, w(40) as usize);
            if len > 65536 || clen > 192 { return Err(EINVAL); }
            let data = if len != 0 { uslice(q(16), len)?.to_vec() } else { Vec::new() };
            let mut ctx = [0u8; 192];
            ctx[..4].copy_from_slice(&(len as u32).to_le_bytes());
            if clen != 0 { ctx[..clen].copy_from_slice(uslice(q(48), clen)?); }
            let began = crate::arch::pit::uptime_us();
            let v = p.run(&mut ctx, false, &data);
            put(at + 4, v)?;
            if size >= 40 { put(at + 36, ((crate::arch::pit::uptime_us() - began) * 1000) as u32)?; }
            Ok(0)
        }
        11 | 12 => {
            let from = w(0);
            let next = if cmd == 11 { PROGS.lock().range(from + 1..).find(|x| x.1.strong_count() > 0).map(|x| *x.0) } else { MAPS.lock().range(from + 1..).find(|x| x.1.strong_count() > 0).map(|x| *x.0) };
            put(at + 4, next.ok_or(ENOENT)?)?;
            Ok(0)
        }
        13 => { let p = PROGS.lock().get(&w(0)).and_then(|p| p.upgrade()).ok_or(ENOENT)?; Ok(devfile::install(Arc::new(ProgFile(p)), RDWR_CLOEXEC)) }
        14 => { let m = MAPS.lock().get(&w(0)).and_then(|m| m.upgrade()).ok_or(ENOENT)?; Ok(devfile::install(Arc::new(MapFile(m)), RDWR_CLOEXEC)) }
        15 => {
            let mut b = [0u8; 80];
            let mut set = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
            let len = if let Ok(p) = prog(w(0)) {
                set(0, p.kind); set(4, p.id); set(20, p.insns.len() as u32 * 8); set(48, p.uid); set(52, p.maps.len() as u32);
                b[64..80].copy_from_slice(&p.name); 80
            } else {
                let m = map(w(0))?;
                for (i, v) in [m.kind, m.id, m.key as u32, m.value as u32, m.most as u32, m.flags].into_iter().enumerate() { set(i * 4, v); }
                b[24..40].copy_from_slice(&m.name); 40
            };
            let len = len.min(w(4) as usize);
            copy_out(q(8), &b[..len])?;
            put(at + 4, len as u32)?;
            Ok(0)
        }
        16 => {
            if w(4) != AT_DEVICE { return Err(EINVAL); }
            let (ids, multi) = crate::cgroup::attached(group(w(0))?);
            let room = w(24) as usize;
            put(at + 24, ids.len() as u32)?;
            put(at + 12, if multi { 2u32 } else { 0 })?;
            if q(16) != 0 { for (i, id) in ids.iter().take(room).enumerate() { put(q(16) + i as u64 * 4, *id)?; } if room < ids.len() { return Err(-28); } }
            Ok(0)
        }
        _ => Err(EINVAL),
    }
}

pub fn sys_bpf(cmd: u32, at: u64, size: u64) -> i64 {
    // (Linux: CAP_BPF, and more for each kind)
    if !crate::syscall::net_admin() || !proc::with_current(|p| p.userns.is_none()) { return EPERM; }
    match call(cmd, at, size) { Ok(n) | Err(n) => if n == ENOTSUPP { EINVAL } else { n } }
}
