//! The AML interpreter.
//!
//! Written from the ACPI specification (6.5, chapters 5, 19 and 20), and as
//! forgiving as other systems have to be, since firmware is only ever tested
//! with one of them: a term that fails while a table is loaded is skipped
//! (and tried again when every table is there: SSDTs may extend devices of
//! one another in any order), never the table, and never the kernel. No
//! index is used unchecked, no loop is without a limit.
//!
//! Terms are evaluated by walking the byte code with recursive functions, on
//! a stack of its own (aml.rs). `dry` walks over a term without doing
//! anything, which is how the end of one that failed is found.
use super::host;
use super::{Object, WrappedObject};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

pub type Id = u32;
pub const ROOT: Id = 0;
type Seg = [u8; 4];
type Code = Arc<[u8]>;

/// A value. Buffers, strings and packages are shared until they are stored
/// somewhere, which copies them.
#[derive(Clone)]
pub enum V {
    None,
    Int(u64),
    Str(Arc<Mutex<Vec<u8>>>),
    Buf(Arc<Mutex<Vec<u8>>>),
    Pkg(Arc<Mutex<Vec<V>>>),
    /// an object of the namespace
    Node(Id),
    /// a name in a package, looked up when it is used
    Name(Id, Arc<Path>),
    /// one element of a buffer, string or package
    Elem(alloc::boxed::Box<V>, usize),
    /// a local variable or an argument somebody holds a reference to
    Cell(Arc<Mutex<V>>),
    Debug,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Path { root: bool, up: u8, segs: Vec<Seg> }

#[derive(Clone)]
pub enum Obj {
    /// a scope somebody opened, or a node that is gone
    None,
    Device, Processor, Thermal, Power,
    Method { code: Code, at: usize, end: usize, args: u8 },
    /// `_OSI`
    Osi,
    Region(Arc<Region>),
    Field(Arc<Field>),
    /// bits of a buffer
    Bits { buf: V, at: usize, len: usize },
    Mutex, Event(u32),
    Data(V),
    Alias(Id),
}

pub struct Region { pub space: u8, pub base: u64, pub len: u64, node: Id, pci: Mutex<Option<Option<(u8, u8, u8)>>> }
enum Behind { Region(Arc<Region>), Index(Id, Id), Bank(Arc<Region>, Id, u64) }
pub struct Field { behind: Behind, flags: u8, at: usize, len: usize }

struct Node { name: Seg, parent: Id, kids: Vec<Id>, obj: Obj }

pub enum E { Not(String), Time }
type R<T> = Result<T, E>;
fn no<T>(s: impl Into<String>) -> R<T> { Err(E::Not(s.into())) }

enum Flow { Next, Break, Continue, Return(V) }

struct Frame { code: Code, scope: Id, args: Vec<V>, locals: [V; 8], made: Vec<Id>, method: bool }

pub struct Vm {
    nodes: Vec<Node>,
    free: Vec<Id>,
    gone: Vec<Id>,
    /// methods declared with External: how many arguments
    externals: BTreeMap<String, u8>,
    pub notes: Vec<(String, u64)>,
    pub wide: bool,
    dry: bool,
    depth: usize,
    calls: usize,
    until: u64,
    /// terms that failed while a table was loaded
    late: Vec<(Code, usize, usize, Id)>,
    collect: bool,
    said: usize,
    pub low: usize,
}

const NEST: usize = 220;
const CALLS: usize = 48;
/// for one evaluation, sleeping included
const LIMIT_US: u64 = 10_000_000;
pub const TOO_LONG: &str = "took too long";

fn seg(s: &[u8]) -> Seg { let mut r = [b'_'; 4]; for (d, c) in r.iter_mut().zip(s) { *d = c.to_ascii_uppercase(); } r }
fn text(s: &Seg) -> &str { core::str::from_utf8(s).unwrap_or("????") }
fn buf(b: Vec<u8>) -> V { V::Buf(Arc::new(Mutex::new(b))) }
fn st(b: &[u8]) -> V { V::Str(Arc::new(Mutex::new(b.to_vec()))) }
fn truth(b: bool) -> V { V::Int(if b { !0 } else { 0 }) }

impl Path {
    pub fn parse(s: &str) -> Path {
        let (root, mut s) = match s.strip_prefix('\\') { Some(r) => (true, r), None => (false, s) };
        let mut up = 0;
        while let Some(r) = s.strip_prefix('^') { up += 1; s = r; }
        Path { root, up, segs: s.split('.').filter(|x| !x.is_empty()).map(|x| seg(x.as_bytes())).collect() }
    }
}
impl core::fmt::Display for Path {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        if self.root { f.write_str("\\")?; }
        for _ in 0..self.up { f.write_str("^")?; }
        for (i, s) in self.segs.iter().enumerate() { if i > 0 { f.write_str(".")?; } f.write_str(text(s))?; }
        Ok(())
    }
}

/// Copy `n` bits from bit `s` of `src` to bit `d` of `dst`; what is outside is zero, or dropped.
fn bits(src: &[u8], s: usize, dst: &mut [u8], d: usize, n: usize) {
    for i in 0..n {
        let v = src.get((s + i) / 8).map_or(0, |b| b >> ((s + i) % 8) & 1);
        if let Some(b) = dst.get_mut((d + i) / 8) { let m = 1 << ((d + i) % 8); if v != 0 { *b |= m } else { *b &= !m } }
    }
}

impl Vm {
    pub fn new(wide: bool) -> Vm {
        let mut v = Vm { nodes: Vec::new(), free: Vec::new(), gone: Vec::new(), externals: BTreeMap::new(), notes: Vec::new(), wide, dry: false, depth: 0, calls: 0,
            until: !0, late: Vec::new(), collect: false, said: 0, low: usize::MAX };
        v.nodes.push(Node { name: *b"\\___", parent: ROOT, kids: Vec::new(), obj: Obj::None });
        for n in [b"_GPE", b"_PR_", b"_SB_", b"_SI_", b"_TZ_"] { v.add(ROOT, *n, Obj::None); }
        v.add(ROOT, *b"_OSI", Obj::Osi);
        v.add(ROOT, *b"_OS_", Obj::Data(st(b"Microsoft Windows NT")));
        v.add(ROOT, *b"_REV", Obj::Data(V::Int(2)));
        v.add(ROOT, *b"_GL_", Obj::Mutex);
        v
    }

    // ------------------------------------------------------------ namespace

    fn add(&mut self, parent: Id, name: Seg, obj: Obj) -> Id {
        let n = Node { name, parent, kids: Vec::new(), obj };
        let id = match self.free.pop() { Some(i) => { self.nodes[i as usize] = n; i } None => { self.nodes.push(n); self.nodes.len() as Id - 1 } };
        self.nodes[parent as usize].kids.push(id);
        id
    }
    fn drop_node(&mut self, id: Id) {
        let p = self.nodes[id as usize].parent;
        self.nodes[p as usize].kids.retain(|k| *k != id);
        self.nodes[id as usize].obj = Obj::None;
        for k in core::mem::take(&mut self.nodes[id as usize].kids) { self.drop_node(k); }
        self.gone.push(id);
    }
    fn kid(&self, id: Id, s: &Seg) -> Option<Id> { self.nodes[id as usize].kids.iter().rev().copied().find(|k| self.nodes[*k as usize].name == *s) }
    fn obj(&self, id: Id) -> &Obj { &self.nodes[id as usize].obj }
    fn real(&self, mut id: Id) -> Id { for _ in 0..8 { if let Obj::Alias(t) = self.obj(id) { id = *t } else { break } } id }
    fn start(&self, scope: Id, p: &Path) -> Id {
        let mut at = if p.root { ROOT } else { scope };
        for _ in 0..p.up { at = self.nodes[at as usize].parent; }
        at
    }
    fn find(&self, scope: Id, p: &Path) -> Option<Id> {
        let mut at = self.start(scope, p);
        if !p.root && p.up == 0 && p.segs.len() == 1 {
            loop {
                if let Some(k) = self.kid(at, &p.segs[0]) { return Some(self.real(k)); }
                if at == ROOT { return None; }
                at = self.nodes[at as usize].parent;
            }
        }
        for s in &p.segs { at = self.real(self.kid(at, s)?); }
        Some(at)
    }
    pub fn lookup(&self, p: &str) -> Option<Id> { self.find(ROOT, &Path::parse(p)) }
    /// The node of a path, made if it is not there (with what is above it).
    fn make(&mut self, scope: Id, p: &Path) -> Id {
        let mut at = self.start(scope, p);
        for s in &p.segs { at = match self.kid(at, s) { Some(k) => self.real(k), None => self.add(at, *s, Obj::None) }; }
        at
    }
    pub fn path(&self, id: Id) -> String {
        if id == ROOT { return String::from("\\"); }
        let mut v = Vec::new();
        let mut at = id;
        while at != ROOT { v.push(at); at = self.nodes[at as usize].parent; }
        let mut s = String::from("\\");
        for (i, n) in v.iter().rev().enumerate() { if i > 0 { s.push('.'); } s.push_str(text(&self.nodes[*n as usize].name)); }
        s
    }
    /// Give a name in `f`'s scope an object. Names a method makes go away with it.
    fn define(&mut self, f: &mut Frame, p: &Path, obj: Obj) -> R<Id> {
        let Some((last, dirs)) = p.segs.split_last() else { return no("a name is empty") };
        let dir = self.make(f.scope, &Path { root: p.root, up: p.up, segs: dirs.to_vec() });
        if let Some(k) = self.kid(dir, last) {
            let old = matches!(self.obj(k), Obj::None);
            // a method that runs again, or inside itself, has names of its own
            if !(f.method && !old) {
                if old { self.nodes[k as usize].obj = obj; }
                return Ok(k);
            }
            if f.made.contains(&k) { self.nodes[k as usize].obj = obj; return Ok(k); }
        }
        let k = self.add(dir, *last, obj);
        if f.method { f.made.push(k); }
        Ok(k)
    }
    pub fn devices(&self) -> Vec<Id> { self.all(|o| matches!(o, Obj::Device)) }
    pub fn zones(&self) -> Vec<Id> { self.all(|o| matches!(o, Obj::Thermal)) }
    fn all(&self, is: impl Fn(&Obj) -> bool) -> Vec<Id> {
        let mut v = Vec::new();
        let mut todo = alloc::vec![ROOT];
        while let Some(n) = todo.pop() {
            if is(self.obj(n)) { v.push(n); }
            todo.extend(self.nodes[n as usize].kids.iter().rev());
        }
        v
    }

    // ------------------------------------------------------------ byte code

    fn byte(&self, f: &Frame, pc: &mut usize) -> R<u8> { match f.code.get(*pc) { Some(b) => { *pc += 1; Ok(*b) } None => no("the code ends early") } }
    fn num(&self, f: &Frame, pc: &mut usize, n: usize) -> R<u64> { let mut v = 0; for i in 0..n { v |= (self.byte(f, pc)? as u64) << (8 * i); } Ok(v) }
    fn peek(&self, f: &Frame, pc: usize) -> u8 { f.code.get(pc).copied().unwrap_or(0) }
    /// PkgLength: where the package ends.
    fn plen(&self, f: &Frame, pc: &mut usize) -> R<usize> { let at = *pc; let n = self.plen_raw(f, pc)?; let e = at + n; if e > f.code.len() || e < *pc { return no("a length goes past the end"); } Ok(e) }
    fn plen_raw(&self, f: &Frame, pc: &mut usize) -> R<usize> {
        let b = self.byte(f, pc)? as usize;
        let n = b >> 6;
        if n == 0 { return Ok(b & 0x3F); }
        let mut v = b & 0xF;
        for i in 0..n { v |= (self.byte(f, pc)? as usize) << (4 + 8 * i); }
        Ok(v)
    }
    fn is_name(b: u8) -> bool { matches!(b, b'A'..=b'Z' | b'_' | b'\\' | b'^' | 0x2E | 0x2F) }
    fn name(&self, f: &Frame, pc: &mut usize) -> R<Path> {
        let mut p = Path { root: false, up: 0, segs: Vec::new() };
        if self.peek(f, *pc) == b'\\' { p.root = true; *pc += 1; }
        while self.peek(f, *pc) == b'^' && *pc < f.code.len() { p.up = p.up.saturating_add(1); *pc += 1; }
        let n = match self.peek(f, *pc) { 0 => { *pc += 1; 0 } 0x2E => { *pc += 1; 2 } 0x2F => { *pc += 1; self.byte(f, pc)? as usize } _ => 1 };
        for _ in 0..n { let mut s = [0; 4]; for c in &mut s { *c = self.byte(f, pc)?; } if !s.iter().all(|c| matches!(c, b'A'..=b'Z' | b'0'..=b'9' | b'_')) { return no("not a name"); } p.segs.push(s); }
        Ok(p)
    }

    // ------------------------------------------------------------ conversions

    fn mask(&self, v: u64) -> u64 { if self.wide { v } else { v & 0xFFFF_FFFF } }
    fn width(&self) -> usize { if self.wide { 8 } else { 4 } }

    /// Follow references, names and data objects to a value; fields are read.
    fn load(&mut self, v: V) -> R<V> {
        let mut v = v;
        for _ in 0..16 {
            v = match v {
                V::Name(scope, p) => match self.find(scope, &p) { Some(n) => V::Node(n), None => return no(format!("{} does not exist", p)) },
                V::Node(n) => match self.obj(n).clone() {
                    Obj::Data(d) => d,
                    Obj::Alias(t) => V::Node(t),
                    Obj::Field(fl) => return self.field_read(&fl),
                    Obj::Bits { buf, at, len } => return self.bits_read(&buf, at, len),
                    Obj::Method { args: 0, .. } => return self.call(n, Vec::new()),
                    _ => return Ok(V::Node(n)),
                },
                V::Elem(c, i) => match &*c {
                    V::Buf(b) | V::Str(b) => V::Int(b.lock().get(i).copied().ok_or(E::Not(String::from("an index is outside")))? as u64),
                    V::Pkg(p) => p.lock().get(i).cloned().ok_or(E::Not(String::from("an index is outside")))?,
                    _ => return no("an index into nothing"),
                },
                V::Cell(c) => c.lock().clone(),
                v => return Ok(v),
            };
        }
        Ok(v)
    }
    fn int(&mut self, v: V) -> R<u64> {
        Ok(match self.load(v)? {
            V::Int(i) => i,
            V::Buf(b) => { let b = b.lock(); let n = self.width(); b.iter().take(n).enumerate().fold(0, |a, (i, x)| a | (*x as u64) << (8 * i)) }
            V::Str(s) => { let s = s.lock(); let t = s.strip_prefix(b"0x").or(s.strip_prefix(b"0X")).unwrap_or(&s); t.iter().map_while(|c| (*c as char).to_digit(16)).fold(0u64, |a, d| a << 4 | d as u64) }
            // (a local that was never set: Windows and Linux go on with 0, and firmware relies on it)
            V::None => 0,
            _ => return no("not a number"),
        })
    }
    fn bytes(&mut self, v: V) -> R<Vec<u8>> {
        Ok(match self.load(v)? {
            V::Int(i) => i.to_le_bytes()[..self.width()].to_vec(),
            V::Buf(b) => b.lock().clone(),
            V::Str(s) => { let mut b = s.lock().clone(); b.push(0); b }
            V::None => alloc::vec![0; self.width()],
            _ => return no("not a buffer"),
        })
    }
    fn string(&mut self, v: V) -> R<Vec<u8>> {
        Ok(match self.load(v)? {
            V::Int(i) => { let w = self.width() * 2; format!("{:0w$X}", i, w = w).into_bytes() }
            V::Buf(b) => b.lock().iter().map(|x| format!("{:02X}", x)).collect::<Vec<_>>().join(" ").into_bytes(),
            V::Str(s) => s.lock().clone(),
            V::Node(n) => self.path(n).into_bytes(),
            _ => return no("not a string"),
        })
    }
    /// A copy that shares nothing with the original.
    fn copy(v: &V, deep: usize) -> V {
        match v {
            V::Buf(b) => buf(b.lock().clone()),
            V::Str(b) => V::Str(Arc::new(Mutex::new(b.lock().clone()))),
            V::Pkg(p) if deep < 16 => { let c: Vec<V> = p.lock().iter().map(|x| Vm::copy(x, deep + 1)).collect(); V::Pkg(Arc::new(Mutex::new(c))) }
            v => v.clone(),
        }
    }

    pub fn export(&mut self, v: V, deep: usize) -> WrappedObject {
        let named = match &v { V::Name(_, p) => Some(format!("{}", p)), _ => None };
        let v = match self.load(v) { Ok(v) => v, Err(_) => return WrappedObject::new(match named { Some(s) => Object::String(s), None => Object::Uninitialized }) };
        WrappedObject::new(match v {
            V::Int(i) => Object::Integer(i),
            V::Str(s) => Object::String(String::from_utf8_lossy(&s.lock()).into_owned()),
            V::Buf(b) => Object::Buffer(b.lock().clone()),
            V::Pkg(p) if deep < 8 => { let l = p.lock().clone(); Object::Package(l.into_iter().map(|x| self.export(x, deep + 1)).collect()) }
            V::Node(n) => if let Obj::Device = self.obj(n) { Object::Device(self.path(n)) } else { Object::Other(self.path(n)) },
            _ => Object::Uninitialized,
        })
    }
    pub fn import(o: &Object) -> V {
        match o {
            Object::Integer(i) => V::Int(*i),
            Object::String(s) => st(s.as_bytes()),
            Object::Buffer(b) => buf(b.clone()),
            Object::Package(p) => V::Pkg(Arc::new(Mutex::new(p.iter().map(|x| Vm::import(x)).collect()))),
            _ => V::None,
        }
    }

    // ------------------------------------------------------------ regions and fields

    /// Where a PCI region's device is: (bus, device, function).
    fn pci_of(&mut self, r: &Region) -> Option<(u8, u8, u8)> {
        if let Some(k) = *r.pci.lock() { return k; }
        let mut chain = Vec::new();
        let mut at = r.node;
        let mut bus = 0u8;
        loop {
            if matches!(self.obj(at), Obj::Device) {
                let id = self.kid(at, b"_HID").and_then(|h| match self.obj(h) { Obj::Data(V::Int(i)) => Some(*i), _ => None });
                let cid = self.kid(at, b"_CID").and_then(|h| match self.obj(h) { Obj::Data(V::Int(i)) => Some(*i), _ => None });
                // PNP0A03, PNP0A08
                if [id, cid].iter().flatten().any(|i| matches!(i, 0x030A_D041 | 0x080A_D041)) {
                    if let Some(b) = self.kid(at, b"_BBN") { if let Ok(b) = self.int(V::Node(b)) { bus = b as u8; } }
                    break;
                }
                if let Some(a) = self.kid(at, b"_ADR") { if let Ok(a) = self.int(V::Node(a)) { chain.push(((a >> 16) as u8 & 31, a as u8 & 7)); } }
            }
            if at == ROOT { break; }
            at = self.nodes[at as usize].parent;
        }
        let mut place = Some((bus, 0, 0));
        for (i, (d, f)) in chain.iter().rev().enumerate() {
            if i > 0 {
                let (b, d, f) = place?;
                let s = host::pci_read(b, d, f, 0x18, 4);
                let hdr = host::pci_read(b, d, f, 0x0C, 4) >> 16 & 0x7F;
                let s = (s >> 8) as u8;
                if hdr != 1 || s == 0 || s == 0xFF { place = None; break; }
                bus = s;
            }
            place = Some((bus, *d, *f));
        }
        *r.pci.lock() = Some(place);
        place
    }
    fn space_read(&mut self, r: &Region, off: u64, n: usize) -> R<u64> {
        let a = r.base.wrapping_add(off);
        Ok(match r.space {
            0 => host::mem_read(a, n),
            1 => host::io_read(a as u16, n),
            2 => match self.pci_of(r) { Some((b, d, f)) => host::pci_read(b, d, f, a, n), None => !0 >> (64 - 8 * n) },
            3 => { let mut v = 0; for i in 0..n { v |= (host::ec_read(a as u8 + i as u8).ok_or(E::Not(String::from("the embedded controller does not answer")))? as u64) << (8 * i); } v }
            5 => { let mut v = 0; for i in 0..n { v |= (host::cmos_read(a as u8 + i as u8) as u64) << (8 * i); } v }
            s => return no(format!("address space {:#x} is not supported", s)),
        })
    }
    fn space_write(&mut self, r: &Region, off: u64, n: usize, v: u64) -> R<()> {
        let a = r.base.wrapping_add(off);
        match r.space {
            0 => host::mem_write(a, n, v),
            1 => host::io_write(a as u16, n, v),
            2 => if let Some((b, d, f)) = self.pci_of(r) { host::pci_write(b, d, f, a, n, v) },
            3 => for i in 0..n { if !host::ec_write(a as u8 + i as u8, (v >> (8 * i)) as u8) { return no("the embedded controller does not answer"); } },
            5 => {} // the clock and the BIOS settings are not the firmware's to rewrite behind our back
            s => return no(format!("address space {:#x} is not supported", s)),
        }
        Ok(())
    }
    /// The size of one access, in bytes.
    fn unit(f: &Field, space: u8, limit: u64) -> usize {
        match f.flags & 0xF {
            2 => 2, 3 => 4, 4 => 8,
            // any: one aligned access that covers the field, if there is one
            0 if space <= 2 => {
                let (a, b) = (f.at / 8, (f.at + f.len).div_ceil(8));
                [1usize, 2, 4, 8].into_iter().find(|n| a / n * n + n >= b && (a / n * n + n) as u64 <= limit && (*n < 8 || space == 0)).unwrap_or(1)
            }
            _ => 1,
        }
    }
    fn unit_io(&mut self, f: &Field, off: usize, n: usize, w: Option<u64>) -> R<u64> {
        match &f.behind {
            Behind::Region(r) => { let r = r.clone(); match w { None => self.space_read(&r, off as u64, n), Some(v) => self.space_write(&r, off as u64, n, v).map(|_| 0) } }
            Behind::Bank(r, bank, val) => {
                let (r, bank, val) = (r.clone(), *bank, *val);
                self.node_store(bank, V::Int(val))?;
                match w { None => self.space_read(&r, off as u64, n), Some(v) => self.space_write(&r, off as u64, n, v).map(|_| 0) }
            }
            Behind::Index(i, d) => {
                let (i, d) = (*i, *d);
                self.node_store(i, V::Int(off as u64))?;
                match w { None => { let v = V::Node(d); self.int(v) } Some(v) => self.node_store(d, V::Int(v)).map(|_| 0) }
            }
        }
    }
    fn unit_of(&self, f: &Field) -> usize { match &f.behind { Behind::Region(r) | Behind::Bank(r, ..) => Vm::unit(f, r.space, r.len), _ => match f.flags & 0xF { 2 => 2, 3 => 4, 4 => 8, _ => 1 } } }
    fn field_read(&mut self, f: &Field) -> R<V> {
        let n = self.unit_of(f);
        if f.len > 8 * 65536 { return no("a field is too long"); }
        let mut out = alloc::vec![0u8; f.len.div_ceil(8).max(1)];
        let first = f.at / (8 * n) * n;
        let mut off = first;
        while off * 8 < f.at + f.len {
            let b = self.unit_io(f, off, n, None)?.to_le_bytes();
            let (from, to) = ((off * 8).max(f.at), (off * 8 + n * 8).min(f.at + f.len));
            bits(&b[..n], from - off * 8, &mut out, from - f.at, to - from);
            off += n;
        }
        Ok(self.from_bits(out, f.len))
    }
    fn from_bits(&self, b: Vec<u8>, len: usize) -> V {
        if len <= self.width() * 8 { V::Int(b.iter().take(8).enumerate().fold(0, |a, (i, x)| a | (*x as u64) << (8 * i))) } else { buf(b) }
    }
    fn field_write(&mut self, f: &Field, v: V) -> R<()> {
        let src = self.raw(v)?;
        let n = self.unit_of(f);
        let mut off = f.at / (8 * n) * n;
        while off * 8 < f.at + f.len {
            let (from, to) = ((off * 8).max(f.at), (off * 8 + n * 8).min(f.at + f.len));
            let mut b = [0u8; 8];
            if to - from < n * 8 { match f.flags >> 5 & 3 { 1 => b = [0xFF; 8], 2 => {} _ => b = self.unit_io(f, off, n, None)?.to_le_bytes() } }
            bits(&src, from - f.at, &mut b[..n], from - off * 8, to - from);
            self.unit_io(f, off, n, Some(u64::from_le_bytes(b) & (!0 >> (64 - 8 * n))))?;
            off += n;
        }
        Ok(())
    }
    /// The bytes that are stored in a field.
    fn raw(&mut self, v: V) -> R<Vec<u8>> { Ok(match self.load(v)? { V::Int(i) => i.to_le_bytes().to_vec(), v => self.bytes(v)? }) }
    fn bits_read(&mut self, b: &V, at: usize, len: usize) -> R<V> {
        let mut out = alloc::vec![0u8; len.div_ceil(8).max(1).min(1 << 20)];
        match b { V::Buf(b) | V::Str(b) => bits(&b.lock(), at, &mut out, 0, len), _ => return no("a field of something that is not a buffer") }
        Ok(self.from_bits(out, len))
    }

    // ------------------------------------------------------------ storing

    fn node_store(&mut self, n: Id, v: V) -> R<()> {
        let n = self.real(n);
        match self.obj(n).clone() {
            Obj::Field(f) => self.field_write(&f, v),
            Obj::Bits { buf: b, at, len } => { let s = self.raw(v)?; match &b { V::Buf(b) | V::Str(b) => bits(&s, 0, &mut b.lock(), at, len), _ => {} } Ok(()) }
            Obj::Data(old) => {
                let v = self.load(v)?;
                // a named object keeps its type
                let new = match &old {
                    V::Int(_) => if matches!(v, V::Int(_) | V::Buf(_) | V::Str(_)) { let i = self.int(v)?; V::Int(self.mask(i)) } else { Vm::copy(&v, 0) },
                    V::Buf(b) if matches!(v, V::Int(_) | V::Buf(_) | V::Str(_)) => {
                        let s = self.bytes(v)?;
                        let mut d = b.lock();
                        if d.is_empty() { *d = s; } else { let k = s.len().min(d.len()); d[..k].copy_from_slice(&s[..k]); d[k..].fill(0); }
                        return Ok(());
                    }
                    V::Str(b) if matches!(v, V::Int(_) | V::Buf(_) | V::Str(_)) => { let s = self.string(v)?; *b.lock() = s; return Ok(()); }
                    V::Pkg(p) => if let V::Pkg(q) = &v { if Arc::ptr_eq(p, q) { return Ok(()); } let V::Pkg(c) = Vm::copy(&v, 0) else { return Ok(()) }; let c = core::mem::take(&mut *c.lock()); *p.lock() = c; return Ok(()); } else { Vm::copy(&v, 0) },
                    _ => Vm::copy(&v, 0),
                };
                self.nodes[n as usize].obj = Obj::Data(new);
                Ok(())
            }
            Obj::None => { let v = self.load(v)?; self.nodes[n as usize].obj = Obj::Data(Vm::copy(&v, 0)); Ok(()) }
            _ => no(format!("{} cannot be written", self.path(n))),
        }
    }
    /// What a Store may go to.
    fn store(&mut self, f: &mut Frame, t: Target, v: V) -> R<()> {
        match t {
            Target::Nothing => Ok(()),
            Target::Local(i) => { let v = self.settle(v)?; f.locals[i] = v; Ok(()) }
            Target::Arg(i) => {
                // an argument that is a reference: to what it refers to
                match f.args.get(i).cloned() {
                    Some(r @ (V::Elem(..) | V::Cell(_) | V::Node(_))) => self.ref_store(r, v),
                    _ => { let v = self.settle(v)?; while f.args.len() <= i { f.args.push(V::None); } f.args[i] = v; Ok(()) }
                }
            }
            Target::Ref(r) => self.ref_store(r, v),
        }
    }
    /// The value a variable gets: data is copied, references stay.
    fn settle(&mut self, v: V) -> R<V> {
        Ok(match v {
            V::Elem(..) | V::Cell(_) => v,
            V::Node(n) if !matches!(self.obj(n), Obj::Data(_) | Obj::Field(_) | Obj::Bits { .. }) => v,
            v => { let v = self.load(v)?; Vm::copy(&v, 0) }
        })
    }
    fn ref_store(&mut self, r: V, v: V) -> R<()> {
        match r {
            V::Node(n) => self.node_store(n, v),
            V::Name(s, p) => match self.find(s, &p) { Some(n) => self.node_store(n, v), None => no(format!("{} does not exist", p)) },
            V::Cell(c) => { let v = self.settle(v)?; *c.lock() = v; Ok(()) }
            V::Elem(c, i) => match &*c {
                V::Buf(b) | V::Str(b) => { let x = self.int(v)? as u8; if let Some(d) = b.lock().get_mut(i) { *d = x; } Ok(()) }
                V::Pkg(p) => { let v = self.settle(v)?; if let Some(d) = p.lock().get_mut(i) { *d = v; } Ok(()) }
                _ => Ok(()),
            },
            V::Debug | V::None => Ok(()),
            _ => no("stored to something that is not a place"),
        }
    }

    // ------------------------------------------------------------ evaluation

    fn deeper(&mut self) -> R<()> {
        let here = 0u8;
        self.low = self.low.min(&raw const here as usize);
        self.depth += 1;
        if self.depth > NEST { return no("too deeply nested"); }
        if host::worked_us() > self.until { return Err(E::Time); }
        Ok(())
    }
    /// Evaluate a term and get its value (no reference).
    fn value(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let v = self.term(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        match v { V::Elem(..) | V::Cell(_) => Ok(v), v => self.load(v) }
    }
    fn number(&mut self, f: &mut Frame, pc: &mut usize) -> R<u64> { let v = self.term(f, pc)?; if self.dry { return Ok(0); } self.int(v) }

    fn term(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let r = self.deeper().and_then(|_| self.term_in(f, pc));
        self.depth -= 1;
        r
    }

    #[inline(never)]
    fn invoke(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let p = self.name(f, pc)?;
        let Some(n) = self.find(f.scope, &p) else {
            // a method that is declared but not there: its arguments are read all the same
            if !self.dry && !self.collect { return no(format!("{} does not exist", p)); }
            let k = self.externals.get(&format!("{}", p)).copied().or_else(|| p.segs.last().and_then(|l| self.externals.get(text(l)).copied())).unwrap_or(0);
            for _ in 0..k { self.term(f, pc)?; }
            return if self.dry { Ok(V::Int(0)) } else { no(format!("{} does not exist", p)) };
        };
        let args = match self.obj(n) { Obj::Method { args, .. } => *args, Obj::Osi => 1, _ => return Ok(V::Node(n)) };
        let mut v = Vec::with_capacity(args as usize);
        for _ in 0..args { let a = self.value(f, pc)?; v.push(a); }
        if self.dry { return Ok(V::Int(0)); }
        self.call(n, v)
    }

    pub fn call(&mut self, n: Id, mut args: Vec<V>) -> R<V> {
        let (code, at, end) = match self.obj(n) {
            Obj::Osi => {
                let s = match args.pop() { Some(a) => self.string(a)?, None => Vec::new() };
                return Ok(truth(super::os_known(&s)));
            }
            Obj::Method { code, at, end, .. } => (code.clone(), *at, *end),
            _ => return self.load(V::Node(n)),
        };
        if self.calls >= CALLS { return no("too many methods inside one another"); }
        self.calls += 1;
        let mut f = Frame { code, scope: n, args, locals: core::array::from_fn(|_| V::None), made: Vec::new(), method: true };
        let r = self.block(&mut f, at, end);
        for m in f.made { self.drop_node(m); }
        self.calls -= 1;
        match r {
            Ok(Flow::Return(v)) => Ok(v),
            Ok(_) => Ok(V::None),
            Err(E::Not(s)) if self.said < 40 && !s.contains(" in \\") => Err(E::Not(format!("{} in {}", s, self.path(n)))),
            Err(e) => Err(e),
        }
    }

    /// Run terms from `pc` to `end`.
    fn block(&mut self, f: &mut Frame, mut pc: usize, end: usize) -> R<Flow> {
        while pc < end {
            let at = pc;
            match self.statement(f, &mut pc) {
                Ok(Flow::Next) => {}
                Ok(x) => return Ok(x),
                Err(E::Time) => return Err(E::Time),
                Err(e) if f.method => return Err(e),
                Err(E::Not(why)) => {
                    // a table: go on behind the term
                    self.dry = true;
                    pc = at;
                    let r = self.statement(f, &mut pc);
                    self.dry = false;
                    if self.collect { self.late.push((f.code.clone(), at, if r.is_ok() { pc } else { end }, f.scope)); } else { self.say(&why); }
                    if r.is_err() || pc <= at { return Ok(Flow::Next); }
                }
            }
        }
        Ok(Flow::Next)
    }
    fn say(&mut self, why: &str) { self.said += 1; if self.said <= 12 { crate::klog!("acpi: {}", why); } }

    fn statement(&mut self, f: &mut Frame, pc: &mut usize) -> R<Flow> {
        let r = self.deeper().and_then(|_| self.statement_in(f, pc));
        self.depth -= 1;
        r
    }

    #[inline(never)]
    fn statement_in(&mut self, f: &mut Frame, pc: &mut usize) -> R<Flow> {
        match self.peek(f, *pc) {
            0xA0 => { // If
                *pc += 1;
                let end = self.plen(f, pc)?;
                let yes = { let mut p = *pc; let v = if self.dry { 0 } else { self.number(f, &mut p)? }; *pc = p; v != 0 };
                let body = *pc;
                *pc = end;
                let mut other = None;
                if self.peek(f, *pc) == 0xA1 && *pc < f.code.len() { *pc += 1; let e = self.plen(f, pc)?; other = Some((*pc, e)); *pc = e; }
                if self.dry { return Ok(Flow::Next); }
                if yes { self.block(f, body, end) } else if let Some((b, e)) = other { self.block(f, b, e) } else { Ok(Flow::Next) }
            }
            0xA1 => { *pc += 1; *pc = self.plen(f, pc)?; Ok(Flow::Next) } // an Else on its own
            0xA2 => { // While
                *pc += 1;
                let end = self.plen(f, pc)?;
                let test = *pc;
                *pc = end;
                if self.dry { return Ok(Flow::Next); }
                loop {
                    if host::worked_us() > self.until { return Err(E::Time); }
                    let mut p = test;
                    if self.number(f, &mut p)? == 0 { return Ok(Flow::Next); }
                    match self.block(f, p, end)? { Flow::Break => return Ok(Flow::Next), r @ Flow::Return(_) => return Ok(r), _ => {} }
                }
            }
            0xA3 => { *pc += 1; Ok(Flow::Next) }
            0xA5 => { *pc += 1; Ok(if self.dry { Flow::Next } else { Flow::Break }) }
            0x9F => { *pc += 1; Ok(if self.dry { Flow::Next } else { Flow::Continue }) }
            0xA4 => {
                *pc += 1;
                let v = self.value(f, pc)?;
                Ok(if self.dry { Flow::Next } else { Flow::Return(v) })
            }
            0x10 => { // Scope
                *pc += 1;
                let end = self.plen(f, pc)?;
                let p = self.name(f, pc)?;
                let from = core::mem::replace(pc, end);
                if self.dry { return Ok(Flow::Next); }
                let n = match self.find(f.scope, &p) { Some(n) => n, None => self.make(f.scope, &p) };
                self.inside(f, n, from, end)
            }
            0x5B if matches!(self.peek(f, *pc + 1), 0x82..=0x85) => {
                let op = self.peek(f, *pc + 1);
                *pc += 2;
                let end = self.plen(f, pc)?;
                let p = self.name(f, pc)?;
                *pc += match op { 0x83 => 6, 0x84 => 3, _ => 0 };
                let from = core::mem::replace(pc, end);
                if self.dry { return Ok(Flow::Next); }
                let n = self.define(f, &p, match op { 0x82 => Obj::Device, 0x83 => Obj::Processor, 0x84 => Obj::Power, _ => Obj::Thermal })?;
                self.inside(f, n, from, end)
            }
            0x14 => { // Method
                *pc += 1;
                let end = self.plen(f, pc)?;
                let p = self.name(f, pc)?;
                let flags = self.byte(f, pc)?;
                let at = core::mem::replace(pc, end);
                if !self.dry { let code = f.code.clone(); self.define(f, &p, Obj::Method { code, at, end, args: flags & 7 })?; }
                Ok(Flow::Next)
            }
            0x08 => { // Name
                *pc += 1;
                let p = self.name(f, pc)?;
                let v = self.value(f, pc)?;
                if !self.dry { let v = self.settle(v)?; self.define(f, &p, Obj::Data(v))?; }
                Ok(Flow::Next)
            }
            0x06 => { // Alias
                *pc += 1;
                let (s, a) = (self.name(f, pc)?, self.name(f, pc)?);
                if self.dry { return Ok(Flow::Next); }
                let Some(s) = self.find(f.scope, &s) else { return no(format!("{} does not exist", s)) };
                self.define(f, &a, Obj::Alias(s))?;
                Ok(Flow::Next)
            }
            0x15 => { // External
                *pc += 1;
                let p = self.name(f, pc)?;
                let (kind, args) = (self.byte(f, pc)?, self.byte(f, pc)?);
                if kind == 8 {
                    self.externals.insert(format!("{}", p), args & 7);
                    if let Some(l) = p.segs.last() { self.externals.entry(String::from(text(l))).or_insert(args & 7); }
                }
                Ok(Flow::Next)
            }
            0x8A..=0x8D | 0x8F => { // CreateDWordField and its like
                let op = self.byte(f, pc)?;
                let b = self.value(f, pc)?;
                let i = self.number(f, pc)? as usize;
                let p = self.name(f, pc)?;
                let (at, len) = match op { 0x8A => (i * 8, 32), 0x8B => (i * 8, 16), 0x8C => (i * 8, 8), 0x8D => (i, 1), _ => (i * 8, 64) };
                self.bit_field(f, b, at, len, &p)?;
                Ok(Flow::Next)
            }
            0x5B => self.extended(f, pc),
            0x86 => { // Notify
                *pc += 1;
                let t = self.target(f, pc)?;
                let v = self.number(f, pc)?;
                if self.dry { return Ok(Flow::Next); }
                if let Target::Ref(r) = t { let n = match r { V::Node(n) => Some(n), v => match self.load(v) { Ok(V::Node(n)) => Some(n), _ => None } }; if let Some(n) = n { if self.notes.len() < 256 { let p = self.path(n); self.notes.push((p, v)); } } }
                Ok(Flow::Next)
            }
            _ => { self.term(f, pc)?; Ok(Flow::Next) }
        }
    }
    fn inside(&mut self, f: &mut Frame, n: Id, from: usize, end: usize) -> R<Flow> {
        let old = core::mem::replace(&mut f.scope, n);
        let r = self.block(f, from, end);
        f.scope = old;
        r
    }
    fn bit_field(&mut self, f: &mut Frame, b: V, at: usize, len: usize, p: &Path) -> R<()> {
        if self.dry { return Ok(()); }
        let b = self.load(b)?;
        if !matches!(b, V::Buf(_) | V::Str(_)) { return no("a field of something that is not a buffer"); }
        self.define(f, p, Obj::Bits { buf: b, at, len })?;
        Ok(())
    }

    /// The statements behind 0x5B.
    #[inline(never)]
    fn extended(&mut self, f: &mut Frame, pc: &mut usize) -> R<Flow> {
        let op = self.peek(f, *pc + 1);
        match op {
            0x01 | 0x02 => { // Mutex, Event
                *pc += 2;
                let p = self.name(f, pc)?;
                if op == 1 { self.byte(f, pc)?; }
                if !self.dry { self.define(f, &p, if op == 1 { Obj::Mutex } else { Obj::Event(0) })?; }
            }
            0x13 => { // CreateField
                *pc += 2;
                let b = self.value(f, pc)?;
                let (at, len) = (self.number(f, pc)? as usize, self.number(f, pc)? as usize);
                let p = self.name(f, pc)?;
                self.bit_field(f, b, at, len, &p)?;
            }
            0x20 => { // Load(object, handle)
                *pc += 2;
                let p = self.name(f, pc)?;
                let t = self.target(f, pc)?;
                if self.dry { return Ok(Flow::Next); }
                let ok = self.load_from(f.scope, &p)?;
                self.store(f, t, truth(ok))?;
            }
            0x2A => { *pc += 2; self.target(f, pc)?; } // Unload
            0x21 | 0x22 => { // Stall, Sleep
                *pc += 2;
                let n = self.number(f, pc)?;
                if !self.dry { if op == 0x21 { host::stall(n.min(10_000)); } else { host::sleep(n.min(2000)); } }
            }
            0x24 | 0x26 | 0x27 => { // Signal, Reset, Release
                *pc += 2;
                let t = self.target(f, pc)?;
                if let Target::Ref(V::Node(n)) = t { if let Obj::Event(c) = &mut self.nodes[n as usize].obj { *c = if op == 0x24 { *c + 1 } else { 0 }; } }
            }
            0x32 => { *pc += 2; let _ = self.num(f, pc, 5)?; self.term(f, pc)?; if !self.dry { crate::klog!("acpi: the firmware reports a fatal error"); } }
            0x80 => { // OperationRegion
                *pc += 2;
                let p = self.name(f, pc)?;
                let space = self.byte(f, pc)?;
                let (base, len) = (self.number(f, pc)?, self.number(f, pc)?);
                if !self.dry { let r = Region { space, base, len, node: f.scope, pci: Mutex::new(None) }; self.define(f, &p, Obj::Region(Arc::new(r)))?; }
            }
            0x88 => { // DataTableRegion
                *pc += 2;
                let p = self.name(f, pc)?;
                let mut key = Vec::new();
                for _ in 0..3 { let v = self.term(f, pc)?; if !self.dry { key.push(self.string(v)?); } }
                if self.dry { return Ok(Flow::Next); }
                let Some((base, len)) = host::table(&key[0]) else { return no("a table is not there") };
                self.define(f, &p, Obj::Region(Arc::new(Region { space: 0, base, len, node: f.scope, pci: Mutex::new(None) })))?;
            }
            0x81 | 0x86 | 0x87 => { // Field, IndexField, BankField
                *pc += 2;
                let end = self.plen(f, pc)?;
                let a = self.name(f, pc)?;
                let b = if op != 0x81 { Some(self.name(f, pc)?) } else { None };
                let bank = if op == 0x87 { self.number(f, pc)? } else { 0 };
                let mut flags = self.byte(f, pc)?;
                let from = core::mem::replace(pc, end);
                if self.dry { return Ok(Flow::Next); }
                let get = |s: &Vm, p: &Path| s.find(f.scope, p).ok_or_else(|| E::Not(format!("{} does not exist", p)));
                let first = get(self, &a)?;
                let second = match &b { Some(b) => Some(get(self, b)?), None => None };
                let region = match self.obj(first) { Obj::Region(r) => Some(r.clone()), _ => None };
                if op != 0x86 && region.is_none() { return no(format!("{} is not a region", a)); }
                let (mut p, mut at) = (from, 0usize);
                while p < end {
                    match self.peek(f, p) {
                        0 => { p += 1; at += self.plen_raw(f, &mut p)?; }
                        1 => { flags = flags & 0xF0 | self.peek(f, p + 1) & 0xF; p += 3; }
                        3 => { flags = flags & 0xF0 | self.peek(f, p + 1) & 0xF; p += 4; }
                        2 => { p += 1; if self.peek(f, p) == 0x11 { self.term(f, &mut p)?; } else { self.name(f, &mut p)?; } }
                        _ => {
                            let mut s = [0; 4];
                            for c in &mut s { *c = self.byte(f, &mut p)?; }
                            let len = self.plen_raw(f, &mut p)?;
                            let behind = match (op, &region, second) { (0x81, Some(r), _) => Behind::Region(r.clone()), (0x87, Some(r), Some(b)) => Behind::Bank(r.clone(), b, bank), (_, _, Some(d)) => Behind::Index(first, d), _ => return no("a field without a region") };
                            self.define(f, &Path { root: false, up: 0, segs: alloc::vec![s] }, Obj::Field(Arc::new(Field { behind, flags, at, len })))?;
                            at += len;
                        }
                    }
                }
            }
            _ => { self.term(f, pc)?; }
        }
        Ok(Flow::Next)
    }

    /// A SuperName or a Target.
    fn target(&mut self, f: &mut Frame, pc: &mut usize) -> R<Target> {
        Ok(match self.peek(f, *pc) {
            0 => { *pc += 1; Target::Nothing }
            b @ 0x60..=0x67 => { *pc += 1; Target::Local((b - 0x60) as usize) }
            b @ 0x68..=0x6E => { *pc += 1; Target::Arg((b - 0x68) as usize) }
            0x5B if self.peek(f, *pc + 1) == 0x31 => { *pc += 2; Target::Nothing }
            b if Vm::is_name(b) => {
                let p = self.name(f, pc)?;
                if self.dry { return Ok(Target::Nothing); }
                match self.find(f.scope, &p) { Some(n) => Target::Ref(V::Node(n)), None => return no(format!("{} does not exist", p)) }
            }
            _ => { let v = self.term(f, pc)?; if self.dry { Target::Nothing } else { Target::Ref(v) } }
        })
    }
    /// What is in a target now, for Increment and its like.
    fn current(&mut self, f: &Frame, t: &Target) -> R<V> {
        match t { Target::Nothing => Ok(V::None), Target::Local(i) => Ok(f.locals[*i].clone()), Target::Arg(i) => Ok(f.args.get(*i).cloned().unwrap_or(V::None)), Target::Ref(v) => Ok(v.clone()) }
    }

    #[inline(never)]
    fn math(&mut self, f: &mut Frame, pc: &mut usize, op: u8) -> R<V> {
        let (a, b) = (self.number(f, pc)?, self.number(f, pc)?);
        let (a, b) = (self.mask(a), self.mask(b));
        let w = self.width() as u64 * 8;
        let rem = if op == 0x78 { Some(self.target(f, pc)?) } else { None };
        let t = self.target(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        let r = match op {
            0x72 => a.wrapping_add(b), 0x74 => a.wrapping_sub(b), 0x77 => a.wrapping_mul(b),
            0x78 => { if b == 0 { return no("division by zero"); } self.store(f, rem.unwrap(), V::Int(a % b))?; a / b }
            0x79 => if b < w { a << b } else { 0 }, 0x7A => if b < w { a >> b } else { 0 },
            0x7B => a & b, 0x7C => !(a & b), 0x7D => a | b, 0x7E => !(a | b), 0x7F => a ^ b,
            _ => { if b == 0 { return no("division by zero"); } a % b }
        };
        let r = V::Int(self.mask(r));
        self.store(f, t, r.clone())?;
        Ok(r)
    }
    #[inline(never)]
    fn compare(&mut self, f: &mut Frame, pc: &mut usize, op: u8) -> R<V> {
        use core::cmp::Ordering::*;
        let (a, b) = (self.value(f, pc)?, self.value(f, pc)?);
        if self.dry { return Ok(V::Int(0)); }
        let (a, b) = (self.load(a)?, self.load(b)?);
        let o = match &a { V::Int(x) => x.cmp(&self.int(b)?), V::Str(s) => { let s = s.lock().clone(); s.cmp(&self.string(b)?) } V::Buf(s) => { let s = s.lock().clone(); s.cmp(&self.bytes(b)?) } _ => { let x = self.int(a)?; x.cmp(&self.int(b)?) } };
        Ok(truth(match op { 0x93 => o == Equal, 0x94 => o == Greater, _ => o == Less }))
    }
    #[inline(never)]
    fn convert(&mut self, f: &mut Frame, pc: &mut usize, op: u8) -> R<V> {
        let v = self.value(f, pc)?;
        let extra = match op { 0x9C => Some((self.number(f, pc)? as usize, 0)), 0x9E => Some((self.number(f, pc)? as usize, self.number(f, pc)? as usize)), _ => None };
        let t = self.target(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        let v = self.load(v)?;
        let r = match op {
            0x96 => buf(self.bytes(v)?),
            0x97 | 0x98 => match &v {
                V::Str(_) => Vm::copy(&v, 0),
                V::Int(i) => st(if op == 0x97 { format!("{}", i) } else { format!("0x{:X}", i) }.as_bytes()),
                V::Buf(b) => { let l: Vec<String> = b.lock().iter().map(|x| if op == 0x97 { format!("{}", x) } else { format!("0x{:02X}", x) }).collect(); st(l.join(",").as_bytes()) }
                _ => return no("cannot be made a string"),
            },
            0x99 => match &v {
                V::Str(s) => { let s = s.lock(); let t = core::str::from_utf8(&s).unwrap_or("").trim(); V::Int(match t.strip_prefix("0x").or(t.strip_prefix("0X")) { Some(h) => u64::from_str_radix(h, 16).unwrap_or(0), None => t.bytes().map_while(|c| (c as char).to_digit(10)).fold(0u64, |a, d| a.wrapping_mul(10).wrapping_add(d as u64)) }) }
                _ => V::Int(self.int(v)?),
            },
            0x9C => { let b = self.bytes(v)?; let n = b.iter().position(|c| *c == 0).unwrap_or(b.len()).min(extra.unwrap().0); st(&b[..n]) }
            _ => {
                let (at, len) = extra.unwrap();
                let cut = |b: &[u8]| { let s = at.min(b.len()); b[s..at.saturating_add(len).clamp(s, b.len())].to_vec() };
                match &v { V::Str(s) => st(&cut(&s.lock())), _ => buf(cut(&self.bytes(v)?)) }
            }
        };
        self.store(f, t, r.clone())?;
        Ok(r)
    }
    #[inline(never)]
    fn concat(&mut self, f: &mut Frame, pc: &mut usize, op: u8) -> R<V> {
        let (a, b) = (self.value(f, pc)?, self.value(f, pc)?);
        let t = self.target(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        let a = self.load(a)?;
        let r = if op == 0x84 {
            // resource templates: one end tag for both
            let body = |mut b: Vec<u8>| { if b.len() >= 2 && b[b.len() - 2] == 0x79 { b.truncate(b.len() - 2); } b };
            let mut x = body(self.bytes(a)?);
            x.extend(body(self.bytes(b)?));
            x.extend([0x79, 0]);
            buf(x)
        } else {
            match &a {
                V::Str(_) | V::Node(_) => { let mut x = self.string(a)?; x.extend(self.string(b)?); st(&x) }
                _ => { let mut x = self.bytes(a)?; let b = self.load(b)?; x.extend(if let V::Str(s) = &b { s.lock().clone() } else { self.bytes(b)? }); buf(x) }
            }
        };
        self.store(f, t, r.clone())?;
        Ok(r)
    }
    #[inline(never)]
    fn package(&mut self, f: &mut Frame, pc: &mut usize, var: bool) -> R<V> {
        let end = self.plen(f, pc)?;
        if self.dry { *pc = end; return Ok(V::Int(0)); }
        let n = if var { self.number(f, pc)? as usize } else { self.byte(f, pc)? as usize };
        if n > 65536 { return no("a package is too large"); }
        let mut v = Vec::with_capacity(n);
        while *pc < end && v.len() < n {
            let b = self.peek(f, *pc);
            if Vm::is_name(b) { let p = self.name(f, pc)?; v.push(V::Name(f.scope, Arc::new(p))); }
            else { let x = self.value(f, pc)?; let x = self.settle(x)?; v.push(x); }
        }
        v.resize_with(n, || V::None);
        *pc = end;
        Ok(V::Pkg(Arc::new(Mutex::new(v))))
    }
    #[inline(never)]
    fn index(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let v = self.value(f, pc)?;
        let i = self.number(f, pc)? as usize;
        let t = self.target(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        let v = self.load(v)?;
        let n = match &v { V::Buf(b) | V::Str(b) => b.lock().len(), V::Pkg(p) => p.lock().len(), _ => return no("an index into something that has no elements") };
        if i >= n { return no(format!("index {} of {}", i, n)); }
        let r = V::Elem(alloc::boxed::Box::new(v), i);
        self.store(f, t, r.clone())?;
        Ok(r)
    }
    #[inline(never)]
    fn find_match(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let p = self.value(f, pc)?;
        let (o1, a) = (self.byte(f, pc)?, self.number(f, pc)?);
        let (o2, b) = (self.byte(f, pc)?, self.number(f, pc)?);
        let from = self.number(f, pc)? as usize;
        if self.dry { return Ok(V::Int(0)); }
        let V::Pkg(p) = self.load(p)? else { return no("Match needs a package") };
        let l = p.lock().clone();
        let ok = |o: u8, x: u64, y: u64| match o { 0 => true, 1 => x == y, 2 => x <= y, 3 => x < y, 4 => x >= y, _ => x > y };
        for (i, x) in l.into_iter().enumerate().skip(from) { if let Ok(x) = self.int(x) { if ok(o1, x, a) && ok(o2, x, b) { return Ok(V::Int(i as u64)); } } }
        Ok(V::Int(self.mask(!0)))
    }
    #[inline(never)]
    fn ask(&mut self, f: &mut Frame, pc: &mut usize, op: u8) -> R<V> {
        let t = self.target(f, pc)?;
        if self.dry { return Ok(V::Int(0)); }
        let v = self.current(f, &t)?;
        if op == 0x8E {
            let n = match &v { V::Node(n) => Some(*n), V::Name(s, p) => self.find(*s, p), _ => None };
            if let Some(n) = n {
                let k = match self.obj(n) { Obj::Data(_) => 0, Obj::Field(_) => 5, Obj::Device => 6, Obj::Event(_) => 7, Obj::Method { .. } | Obj::Osi => 8, Obj::Mutex => 9, Obj::Region(_) => 10, Obj::Power => 11, Obj::Processor => 12, Obj::Thermal => 13, Obj::Bits { .. } => 14, _ => 0 };
                if k != 0 { return Ok(V::Int(k)); }
            }
            return Ok(V::Int(match self.load(v)? { V::Int(_) => 1, V::Str(_) => 2, V::Buf(_) => 3, V::Pkg(_) => 4, V::Debug => 16, _ => 0 }));
        }
        Ok(V::Int(match self.load(v)? { V::Buf(b) | V::Str(b) => b.lock().len(), V::Pkg(p) => p.lock().len(), V::Int(_) => self.width(), _ => return no("SizeOf of something without a size") } as u64))
    }
    #[inline(never)]
    fn reference(&mut self, f: &mut Frame, pc: &mut usize, conditional: bool) -> R<V> {
        let b = self.peek(f, *pc);
        let r = match b {
            // a variable becomes a cell that both sides see
            0x60..=0x6E => {
                *pc += 1;
                if self.dry { V::None } else {
                    let i = (b - 0x60) as usize;
                    while f.args.len() < 7 { f.args.push(V::None); }
                    let slot = if i < 8 { &mut f.locals[i] } else { &mut f.args[i - 8] };
                    match slot { r @ (V::Node(_) | V::Elem(..) | V::Cell(_)) => r.clone(), v => { let c = V::Cell(Arc::new(Mutex::new(core::mem::replace(v, V::None)))); *v = c.clone(); c } }
                }
            }
            b if Vm::is_name(b) => { let p = self.name(f, pc)?; if self.dry { V::None } else { match self.find(f.scope, &p) { Some(n) => V::Node(n), None if conditional => V::None, None => return no(format!("{} does not exist", p)) } } }
            _ => self.term(f, pc)?,
        };
        if !conditional { return Ok(r); }
        let t = self.target(f, pc)?;
        if self.dry || matches!(r, V::None) { return Ok(V::Int(0)); }
        // (a variable gets the reference itself)
        match t { Target::Local(i) => f.locals[i] = r, t => { let _ = self.store(f, t, r); } }
        Ok(truth(true))
    }

    #[inline(never)]
    fn more(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let op = self.byte(f, pc)?;
        Ok(match op {
            0x12 => self.reference(f, pc, true)?,
            0x23 => { let t = self.target(f, pc)?; self.num(f, pc, 2)?; let _ = t; V::Int(0) } // Acquire: nobody else is here
            0x25 => { // Wait
                let t = self.target(f, pc)?;
                let _ = self.number(f, pc)?;
                if let Target::Ref(V::Node(n)) = t { if let Obj::Event(c) = &mut self.nodes[n as usize].obj { if *c > 0 { *c -= 1; return Ok(V::Int(0)); } } }
                truth(true)
            }
            0x28 | 0x29 => { // FromBCD, ToBCD
                let v = self.number(f, pc)?;
                let t = self.target(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                let r = if op == 0x28 { (0..16).rev().fold(0u64, |a, i| a.wrapping_mul(10).wrapping_add(v >> (4 * i) & 15)) } else { let (mut v, mut r) = (v, 0u64); for i in 0..16 { r |= (v % 10) << (4 * i); v /= 10; } r };
                self.store(f, t, V::Int(r))?;
                V::Int(r)
            }
            0x30 => V::Int(2),
            0x31 => V::Debug,
            0x33 => V::Int(host::now_us().wrapping_mul(10)),
            0x1F => { for _ in 0..6 { self.term(f, pc)?; } V::Int(0) } // LoadTable: every table is loaded already
            _ => return no(format!("unknown operation 5b {:02x}", op)),
        })
    }

    #[inline(never)]
    fn term_in(&mut self, f: &mut Frame, pc: &mut usize) -> R<V> {
        let b = self.peek(f, *pc);
        if Vm::is_name(b) { return self.invoke(f, pc); }
        let op = self.byte(f, pc)?;
        match op {
            0x00 => Ok(V::Int(0)),
            0x01 => Ok(V::Int(1)),
            0xFF => Ok(V::Int(self.mask(!0))),
            0x0A => Ok(V::Int(self.num(f, pc, 1)?)),
            0x0B => Ok(V::Int(self.num(f, pc, 2)?)),
            0x0C => Ok(V::Int(self.num(f, pc, 4)?)),
            0x0E => Ok(V::Int(self.num(f, pc, 8)?)),
            0x0D => { let s = *pc; while self.byte(f, pc)? != 0 {} Ok(st(&f.code[s..*pc - 1])) }
            0x11 => {
                let end = self.plen(f, pc)?;
                if self.dry { *pc = end; return Ok(V::Int(0)); }
                let n = self.number(f, pc)? as usize;
                if n > 1 << 20 || *pc > end { return no("a buffer is too large"); }
                let mut v = f.code[*pc..end].to_vec();
                if n > v.len() { v.resize(n, 0); }
                *pc = end;
                Ok(buf(v))
            }
            0x12 | 0x13 => self.package(f, pc, op == 0x13),
            0x60..=0x67 => Ok(f.locals[(op - 0x60) as usize].clone()),
            0x68..=0x6E => Ok(f.args.get((op - 0x68) as usize).cloned().unwrap_or(V::None)),
            0x70 => { // Store
                let v = self.value(f, pc)?;
                let t = self.target(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                self.store(f, t, v.clone())?;
                Ok(v)
            }
            0x9D => { // CopyObject
                let v = self.value(f, pc)?;
                let t = self.target(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                let v = self.settle(v)?;
                match t { Target::Ref(V::Node(n)) if matches!(self.obj(n), Obj::Data(_) | Obj::None) => self.nodes[n as usize].obj = Obj::Data(v.clone()), t => self.store(f, t, v.clone())? }
                Ok(v)
            }
            0x71 => self.reference(f, pc, false),
            0x83 => { // DerefOf
                let v = self.term(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                match v {
                    // a string names an object
                    V::Str(s) => { let s = String::from_utf8_lossy(&s.lock()).into_owned(); match self.find(f.scope, &Path::parse(&s)) { Some(n) => self.load(V::Node(n)), None => no(format!("{} does not exist", s)) } }
                    v => self.load(v),
                }
            }
            0x72 | 0x74 | 0x77..=0x7F | 0x85 => self.math(f, pc, op),
            0x73 | 0x84 => self.concat(f, pc, op),
            0x75 | 0x76 => {
                let t = self.target(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                let v = self.current(f, &t)?;
                let i = self.int(v)?;
                let r = V::Int(self.mask(if op == 0x75 { i.wrapping_add(1) } else { i.wrapping_sub(1) }));
                self.store(f, t, r.clone())?;
                Ok(r)
            }
            0x80..=0x82 => { // Not, FindSetLeftBit, FindSetRightBit
                let v = self.number(f, pc)?;
                let v = self.mask(v);
                let t = self.target(f, pc)?;
                if self.dry { return Ok(V::Int(0)); }
                let r = V::Int(match op { 0x80 => self.mask(!v), 0x81 => 64 - v.leading_zeros() as u64, _ => if v == 0 { 0 } else { v.trailing_zeros() as u64 + 1 } });
                self.store(f, t, r.clone())?;
                Ok(r)
            }
            0x87 | 0x8E => self.ask(f, pc, op),
            0x88 => self.index(f, pc),
            0x89 => self.find_match(f, pc),
            0x90 | 0x91 => { let (a, b) = (self.number(f, pc)?, self.number(f, pc)?); Ok(truth(if op == 0x90 { a != 0 && b != 0 } else { a != 0 || b != 0 })) }
            0x92 => { let v = self.number(f, pc)?; Ok(truth(v == 0)) }
            0x93..=0x95 => self.compare(f, pc, op),
            0x96..=0x99 | 0x9C | 0x9E => self.convert(f, pc, op),
            0x5B => self.more(f, pc),
            _ => no(format!("unknown operation {:02x}", op)),
        }
    }

    // ------------------------------------------------------------ from outside

    fn begin(&mut self) { self.until = host::worked_us() + LIMIT_US; self.depth = 0; self.calls = 0; self.dry = false; }
    fn finish(&mut self) { let g = core::mem::take(&mut self.gone); self.free.extend(g); }

    /// Load a table's code (without its header).
    pub fn table(&mut self, code: &[u8]) -> Result<(), String> {
        self.begin();
        self.collect = true;
        let r = self.run(Arc::from(code), 0, code.len(), ROOT);
        self.collect = false;
        r
    }
    fn run(&mut self, code: Code, at: usize, end: usize, scope: Id) -> Result<(), String> {
        let mut f = Frame { code, scope, args: Vec::new(), locals: core::array::from_fn(|_| V::None), made: Vec::new(), method: false };
        match self.block(&mut f, at, end) { Ok(_) => Ok(()), Err(E::Not(s)) => Err(s), Err(E::Time) => Err(String::from(TOO_LONG)) }
    }
    /// Every table is there: what failed gets its second chance.
    pub fn again(&mut self) {
        for (code, at, end, scope) in core::mem::take(&mut self.late) { self.begin(); let _ = self.run(code, at, end, scope); }
        self.finish();
    }
    /// Load(): a table in memory, or in a buffer.
    fn load_from(&mut self, scope: Id, p: &Path) -> R<bool> {
        let Some(n) = self.find(scope, p) else { return no(format!("{} does not exist", p)) };
        let b = match self.obj(n).clone() {
            Obj::Region(r) if r.space == 0 && r.base != 0 => {
                let len = host::mem_read(r.base + 4, 4).min(r.len.max(36));
                if !(36..=1 << 20).contains(&len) { return Ok(false); }
                (0..len).map(|i| host::mem_read(r.base + i, 1) as u8).collect()
            }
            Obj::Region(_) => return Ok(false),
            _ => self.bytes(V::Node(n))?,
        };
        if b.len() < 36 || &b[..4] != b"SSDT" { return Ok(false); }
        let len = (u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize).clamp(36, b.len());
        crate::klog!("acpi: the firmware loads another table, {} ({} bytes)", String::from_utf8_lossy(&b[16..24]).trim(), len);
        let code: Code = Arc::from(&b[36..len]);
        let mut f = Frame { code, scope: ROOT, args: Vec::new(), locals: core::array::from_fn(|_| V::None), made: Vec::new(), method: false };
        self.block(&mut f, 0, len - 36)?;
        Ok(true)
    }

    pub fn eval(&mut self, path: &str, args: Vec<V>) -> Result<WrappedObject, String> {
        let Some(n) = self.lookup(path) else { return Err(format!("{} does not exist", path)) };
        self.begin();
        let r = match self.call(n, args) { Ok(v) => Ok(self.export(v, 0)), Err(E::Not(s)) => Err(s), Err(E::Time) => Err(String::from(TOO_LONG)) };
        self.finish();
        r
    }

    /// `_STA` and `_INI` of every device, from the root down.
    pub fn initialize(&mut self) -> usize {
        let mut n = 0;
        for p in ["\\_INI", "\\_SB._INI"] { if self.lookup(p).is_some() { if let Err(e) = self.eval(p, Vec::new()) { self.say(&format!("{}: {}", p, e)); } } }
        let mut todo = self.nodes[ROOT as usize].kids.clone();
        while let Some(d) = todo.pop() {
            if matches!(self.obj(d), Obj::Device | Obj::Processor | Obj::Thermal) {
                let p = self.path(d);
                let sta = match self.kid(d, b"_STA") { Some(_) => match self.eval(&format!("{}._STA", p), Vec::new()) { Ok(o) => if let Object::Integer(v) = &*o { *v } else { 0 }, Err(e) => { self.say(&format!("{}._STA: {}", p, e)); 8 } }, None => 0xF };
                if sta & 1 != 0 {
                    n += 1;
                    if self.kid(d, b"_INI").is_some() { if let Err(e) = self.eval(&format!("{}._INI", p), Vec::new()) { self.say(&format!("{}._INI: {}", p, e)); } }
                } else if sta & 8 == 0 { continue; }
            } else if !matches!(self.obj(d), Obj::None) { continue; }
            todo.extend(self.nodes[d as usize].kids.iter().copied());
        }
        n
    }
}

enum Target { Nothing, Local(usize), Arg(usize), Ref(V) }
