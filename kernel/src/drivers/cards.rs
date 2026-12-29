//! Sound cards inside the computer beside the built-in one: displays with
//! loudspeakers at HDMI and DisplayPort (hdmi.rs), and the sound chips from before
//! High Definition Audio (ac97.rs). Each is an ALSA card of its own that may come and
//! go, as those of USB devices do (uaudio.rs).
//!
//! What is locked, in this order: the cards, what hdmi.rs knows of its outputs, the
//! controller. The timer looks at the registers of a stream and at nothing else.
use super::sound::{self, Back, Ioctl, Pcm};
use crate::mm::shm::ShmObj;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use spin::Mutex;

/// What a card says of itself. `id`: ALSA's short name, letters, digits and _;
/// `dir`: its device in /sys.
pub struct About { pub id: String, pub driver: &'static str, pub name: String, pub long: String, pub dir: String }

struct Card { n: u8, about: About, dev: Box<dyn Back + Send>, pcm: [Pcm; 2], links: Vec<String> }

static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
pub fn let_go() { crate::guard::unlock(&CARDS); }

/// A new card. Returns its number, None if there are too many.
pub fn add(mut about: About, dev: Box<dyn Back + Send>) -> Option<u8> {
    let mut g = CARDS.lock();
    let Some(n) = sound::take_number() else { crate::klog!("sound: {}: too many sound cards", about.name); return None };
    if g.iter().any(|c| c.about.id == about.id) { let _ = write!(about.id, "_{}", n); }
    let word: String = about.name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    let at = about.dir.rsplit('/').next().unwrap_or("");
    let props = format!("SOUND_INITIALIZED=1\nID_BUS=pci\nID_MODEL={}\nID_PATH=pci-{}\n", word, at);
    let links = sound::publish(n, &about.dir, &about.id, &props, [dev.has(0), dev.has(1)]);
    crate::klog!("sound: {} is card {} ({})", about.name, sound::number(n), about.id);
    g.push(Card { n, about, dev, pcm: [sound::pcm_new(n, 0), sound::pcm_new(n, 1)], links });
    drop(g);
    crate::proc::event();
    Some(n)
}

/// The card is gone. Programs that use it hear of an error.
pub fn remove(n: u8) {
    let Some(mut c) = ({ let mut g = CARDS.lock(); let k = g.iter().position(|c| c.n == n); k.map(|k| g.remove(k)) }) else { return };
    for i in 0..2 { if c.pcm[i].in_use() { c.dev.run(i, false); c.dev.release(i); } sound::unplugged(&mut c.pcm[i]); }
    let k = sound::number(n);
    sound::retract(n, &c.about.dir, &c.links);
    crate::klog!("sound: {} (card {}) is gone", c.about.name, k);
    crate::proc::event();
}

/// The computer goes to sleep.
pub fn suspend() {
    for c in CARDS.lock().iter_mut() { for p in &mut c.pcm { if p.in_use() { sound::halt(&*c.dev, p); } } }
}

/// Timer tick: the pointers follow the streams, and what was played falls silent.
pub fn tick() {
    let Some(mut g) = CARDS.try_lock() else { return };
    for c in g.iter_mut() { for p in &mut c.pcm { sound::update(&*c.dev, p); } }
}

fn with<R>(n: u8, f: impl FnOnce(&mut Card) -> R) -> Option<R> { CARDS.lock().iter_mut().find(|c| c.n == n).map(f) }
fn way(sub: u8) -> usize { if sub == 3 { 1 } else { 0 } }

pub fn is(n: u8) -> bool { with(n, |_| ()).is_some() }

pub fn pcm(n: u8, sub: u8, key: usize, nr: u32, b: &mut [u8], data: &mut sound::Data, nonblock: bool, append: bool) -> Ioctl {
    with(n, |c| sound::pcm_on(&mut *c.dev, &mut c.pcm[way(sub)], key, nr, b, data, nonblock, append)).unwrap_or(Ioctl::Done(-19))
}

/// None: no such card here.
pub fn poll(n: u8, sub: u8) -> Option<u16> {
    let Some(mut g) = CARDS.try_lock() else { return Some(0) };
    let c = g.iter_mut().find(|c| c.n == n)?;
    let p = &mut c.pcm[way(sub)];
    sound::update(&*c.dev, p);
    Some(sound::ready(p))
}

pub fn close(n: u8, sub: u8, key: usize) -> bool {
    with(n, |c| if sound::left(&mut c.pcm[way(sub)], key) { c.dev.run(way(sub), false); c.dev.release(way(sub)); }).is_some()
}

pub fn ring(n: u8, sub: u8, key: usize) -> Option<Arc<ShmObj>> { with(n, |c| if c.pcm[way(sub)].used_by(key) { c.dev.ring(way(sub)) } else { None }).flatten() }

/// /dev/snd/controlCn
pub fn control(n: u8, key: usize, nr: u32, b: &mut [u8], arg: u64) -> i64 {
    if let Some(r) = sound::control_elems(n, key, nr, b, arg) { return r; }
    let get = |b: &[u8], o: usize| b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    with(n, |c| match nr {
        0x00 => { sound::wr_u32(b, 0, 0x0002_0008); 0 }
        0x01 => {
            b.fill(0);
            sound::wr_u32(b, 0, sound::number(n) as u32);
            sound::wr_str(b, 8, 16, &c.about.id);
            sound::wr_str(b, 24, 16, c.about.driver);
            sound::wr_str(b, 40, 32, &c.about.name);
            sound::wr_str(b, 72, 80, &c.about.long);
            sound::wr_str(b, 168, 80, c.about.driver);
            0
        }
        0x30 => { let cur = get(b, 0) as i32; sound::wr_u32(b, 0, if cur < 0 { 0 } else { u32::MAX }); 0 }
        0x31 => {
            let (dev, stream) = (get(b, 0), get(b, 8));
            if dev != 0 || stream > 1 || !c.dev.has(stream as usize) { return -2; }
            let (name, id) = c.dev.title();
            sound::pcm_info(b, n, stream, id, &name);
            0
        }
        0x32 | 0xd0 | 0xd1 => 0,
        0x40..=0x42 => -2,
        _ => -25,
    }).unwrap_or(-19)
}

/// For /proc/asound/cards
pub fn list() -> String {
    let mut s = String::new();
    for c in CARDS.lock().iter() { let _ = write!(s, "{:2} [{:<15}]: {} - {}\n                      {}\n", sound::number(c.n), c.about.id, c.about.driver, c.about.name, c.about.long); }
    s
}

/// For /proc/driver/sound
pub fn report() -> String {
    let mut s = String::new();
    for c in CARDS.lock().iter() {
        let _ = writeln!(s, "card {}: {}", sound::number(c.n), c.about.long);
        for i in 0..2 { if c.dev.has(i) { let _ = writeln!(s, "  {}: {}, at {}", ["plays", "records"][i], c.pcm[i].says(), c.dev.at(i)); } }
    }
    s
}
