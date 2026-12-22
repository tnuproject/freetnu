//! Reassembly of IPv4 and IPv6 fragments. Everything here comes from the
//! network, so all of it is bounded: the size of a datagram, how many can be
//! incomplete at once, the memory they hold and how long they wait.
use super::addr::IpAddr;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

const TIMEOUT_MS: u64 = 30_000;
const MAX_DATAGRAMS: usize = 256;
const MAX_BYTES: usize = 4 << 20;
/// What a stored fragment costs besides its data (tiny fragments must not
/// be free).
const OVERHEAD: usize = 64;

pub type Key = (IpAddr, IpAddr, u32, u8); // source, destination, id, protocol

struct Partial { parts: BTreeMap<usize, Vec<u8>>, total: Option<usize>, have: usize, expires: u64 }

pub struct Reassembly { q: BTreeMap<Key, Partial>, bytes: usize }

impl Reassembly {
    pub const fn new() -> Self { Reassembly { q: BTreeMap::new(), bytes: 0 } }

    fn drop_key(&mut self, k: &Key) -> Option<Partial> {
        let p = self.q.remove(k)?;
        self.bytes -= p.have + p.parts.len() * OVERHEAD;
        Some(p)
    }

    pub fn expire(&mut self, now: u64) {
        let old: Vec<Key> = self.q.iter().filter(|(_, p)| p.expires <= now).map(|(k, _)| *k).collect();
        for k in old { self.drop_key(&k); }
    }

    /// Add the fragment at byte `off`; `more`: not the last one. Returns the
    /// payload once it is complete. Fragments that overlap or contradict each
    /// other discard the datagram (RFC 5722: only attacks send them), an exact
    /// repetition is ignored.
    pub fn add(&mut self, key: Key, off: usize, more: bool, d: &[u8], now: u64) -> Option<Vec<u8>> {
        let end = off + d.len();
        if d.is_empty() || end > 65535 || more && d.len() % 8 != 0 { self.drop_key(&key); return None; }
        while !self.q.contains_key(&key) && self.q.len() >= MAX_DATAGRAMS || self.bytes + d.len() + OVERHEAD > MAX_BYTES {
            let oldest = self.q.iter().min_by_key(|(_, p)| p.expires).map(|(k, _)| *k)?;
            self.drop_key(&oldest);
        }
        let p = self.q.entry(key).or_insert_with(|| Partial { parts: BTreeMap::new(), total: None, have: 0, expires: now + TIMEOUT_MS });
        if p.parts.get(&off).map_or(false, |x| x[..] == *d) { return None; }
        let before = p.parts.range(..=off).next_back().map_or(false, |(o, x)| o + x.len() > off);
        let after = p.parts.range(off..).next().map_or(false, |(o, _)| *o < end);
        let last = p.parts.iter().next_back().map_or(0, |(o, x)| o + x.len());
        let size = match p.total { Some(t) => end > t || !more && end != t, None => !more && last > end };
        if before || after || size { self.drop_key(&key); return None; }
        if !more { p.total = Some(end); }
        p.have += d.len();
        p.parts.insert(off, d.to_vec());
        self.bytes += d.len() + OVERHEAD;
        // no overlaps and nothing past the end: enough bytes means no holes
        if p.total != Some(p.have) { return None; }
        let p = self.drop_key(&key)?;
        let mut out = Vec::with_capacity(p.have);
        for x in p.parts.values() { out.extend_from_slice(x); }
        Some(out)
    }
}
