//! The question for a passphrase before the system has started: on the console
//! (screen and serial line), or, where the start shows a picture instead of
//! text, as a padlock and a field that fills with dots.
use super::luks::Secret;
use crate::drivers::splash;
use crate::tty;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Ask { before: tty::Termios, picture: bool }

impl Ask {
    pub fn new(what: &str) -> Ask {
        let before = tty::termios(0);
        let mut t = before;
        t.lflag = 0;
        t.iflag = 0;
        tty::set_termios(0, t, true);
        let picture = splash::hides() && splash::plain();
        if !picture { say(&format!("\nThe disk of this computer is encrypted ({}).\n", what)); }
        Ask { before, picture }
    }

    /// What is typed, up to Enter.
    pub fn line(&mut self) -> Secret {
        // (room from the start: a vector that grows leaves copies behind)
        let mut l = Secret(Vec::with_capacity(1024));
        let mut skip = 0;
        if self.picture { splash::field(Some(0), 0); } else { say("Passphrase: "); }
        loop {
            let mut b = [0u8; 1];
            if tty::read(0, &mut b) != Some(1) { wait(); continue; }
            // arrows and the like
            match (skip, b[0]) {
                (1, b'[' | b'O') => { skip = 2; continue; }
                (1, _) => skip = 0,
                (2, c) => { if (0x40..0x7f).contains(&c) { skip = 0; } continue; }
                _ => {}
            }
            let before = chars(&l.0);
            match b[0] {
                0x1b => { skip = 1; continue; }
                b'\r' | b'\n' => {
                    if self.picture { splash::field(None, 0); } else { say("\n"); }
                    if l.0.is_empty() { if self.picture { splash::field(Some(0), 0); } else { say("Passphrase: "); } continue; }
                    if !self.picture { say("Checking... "); }
                    return l;
                }
                8 | 0x7f => while let Some(c) = l.0.pop() { if c & 0xc0 != 0x80 { break; } },
                0x15 => { super::kdf::wipe(&mut l.0); l.0.clear(); }
                c if c >= 0x20 && l.0.len() < 512 => l.0.push(c),
                _ => {}
            }
            let now = chars(&l.0);
            if self.picture { splash::field(Some(now), 0); }
            else if now > before { say("*"); }
            else { for _ in now..before { say("\x08 \x08"); } }
        }
    }

    /// It was not right.
    pub fn no(&mut self, why: &str) {
        if self.picture {
            crate::klog!("luks: {}", why);
            let t = crate::arch::pit::uptime_ms();
            loop {
                let d = crate::arch::pit::uptime_ms() - t;
                if d >= 420 { break; }
                // from side to side, less and less
                let phase = [0i64, 7, 10, 7, 0, -7, -10, -7][(d / 17 % 8) as usize];
                splash::field(Some(0), (phase * (420 - d as i64) / 420) as i32);
                wait();
            }
        } else { say(why); say("\n"); }
        tty::flush_input(0);
    }

    pub fn done(&mut self) { if !self.picture { say("\n"); } }
}

impl Drop for Ask { fn drop(&mut self) { tty::set_termios(0, self.before, true); if self.picture { splash::field(None, 0); } } }

fn chars(b: &[u8]) -> usize { b.iter().filter(|c| *c & 0xc0 != 0x80).count() }
fn say(s: &str) { let s = String::from(s); tty::write(0, s.as_bytes()); }
/// A few milliseconds. No interrupt comes yet: look after the keyboards here.
fn wait() {
    for _ in 0..8 { crate::drivers::keyboard::irq(); }
    crate::drivers::keyboard::tick();
    tty::poll_serial();
    crate::drivers::xhci::poll();
    let t = crate::arch::pit::uptime_us();
    while crate::arch::pit::uptime_us() - t < 3000 { core::hint::spin_loop(); }
}
