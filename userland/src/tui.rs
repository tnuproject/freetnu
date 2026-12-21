//! Tiny TUI toolkit (dialogs, menus, inputs, progress bars) for sysinstall
//! and other full-screen tools.
use crate::term::{self, Key, Keys};
use crate::{print, io};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub struct Tui { pub keys: Keys, pub cols: usize, pub rows: usize, old_mode: u64, pub title: String }

pub const BG: &str = "\x1b[0;37;44m";
pub const DLG: &str = "\x1b[0;30;47m";
pub const DLG_TITLE: &str = "\x1b[1;34;47m";
pub const SEL: &str = "\x1b[1;97;44m";
pub const BTN: &str = "\x1b[0;30;47m";
pub const BTN_SEL: &str = "\x1b[1;97;41m";
pub const FIELD: &str = "\x1b[0;97;40m";

impl Tui {
    pub fn new(title: &str) -> Self {
        let (cols, rows) = term::size();
        let old_mode = term::raw();
        print!("\x1b[?25l");
        Tui { keys: Keys::new(), cols, rows, old_mode, title: String::from(title) }
    }
    pub fn end(&mut self) { print!("\x1b[0m\x1b[2J\x1b[H\x1b[?25h"); io::flush(); term::set_mode(self.old_mode); }

    pub fn background(&self, footer: &str) {
        let mut o = String::new();
        o.push_str(BG); o.push_str("\x1b[2J\x1b[H");
        o.push_str(&format!("\x1b[1;97;44m {}", self.title));
        o.push_str(&format!("{}\x1b[2;1H{}", BG, "─".repeat(self.cols)));
        o.push_str(&format!("\x1b[{};1H{}{:<w$}", self.rows, "\x1b[0;30;46m", format!(" {}", footer), w = self.cols));
        print!("{}", o);
    }

    /// Draw a dialog box with shadow; returns (x, y) of the inner top-left.
    pub fn dialog(&self, w: usize, h: usize, title: &str) -> (usize, usize) {
        let x = (self.cols.saturating_sub(w)) / 2; let y = (self.rows.saturating_sub(h)) / 2;
        let mut o = String::new();
        for r in 0..h {
            o.push_str(&format!("\x1b[{};{}H{}", y + r + 1, x + 1, DLG));
            let (l, m, rr) = if r == 0 { ('┌', '─', '┐') } else if r == h - 1 { ('└', '─', '┘') } else { ('│', ' ', '│') };
            o.push(l); for _ in 0..w - 2 { o.push(m); } o.push(rr);
            if r > 0 { o.push_str(&format!("\x1b[0;30;40m  ")); }
        }
        o.push_str(&format!("\x1b[{};{}H\x1b[0;30;40m{}", y + h + 1, x + 3, " ".repeat(w)));
        if !title.is_empty() { o.push_str(&format!("\x1b[{};{}H{} {} ", y + 1, x + 1 + (w - title.chars().count() - 2) / 2, DLG_TITLE, title)); }
        print!("{}", o);
        (x + 2, y + 1)
    }

    pub fn text_at(&self, x: usize, y: usize, s: &str) { print!("\x1b[{};{}H{}{}", y + 1, x + 1, DLG, s); }

    fn wrap(text: &str, w: usize) -> Vec<String> {
        let mut out = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                if line.chars().count() + word.chars().count() + 1 > w && !line.is_empty() { out.push(core::mem::take(&mut line)); }
                if !line.is_empty() { line.push(' '); }
                line.push_str(word);
            }
            out.push(line);
        }
        out
    }

    fn buttons(&self, x: usize, y: usize, w: usize, labels: &[&str], sel: usize) {
        let total: usize = labels.iter().map(|l| l.chars().count() + 4).sum::<usize>() + labels.len().saturating_sub(1) * 2;
        let mut cx = x + (w.saturating_sub(total)) / 2;
        for (i, l) in labels.iter().enumerate() {
            print!("\x1b[{};{}H{}< {} >", y + 1, cx + 1, if i == sel { BTN_SEL } else { BTN }, l);
            cx += l.chars().count() + 6;
        }
    }

    /// Message with buttons; returns the chosen button index.
    pub fn message(&mut self, title: &str, text: &str, labels: &[&str]) -> usize {
        let w = (self.cols * 2 / 3).clamp(40, 76);
        let lines = Self::wrap(text, w - 6);
        let h = lines.len() + 6;
        let mut sel = 0;
        loop {
            let (x, y) = self.dialog(w, h, title);
            for (i, l) in lines.iter().enumerate() { self.text_at(x + 1, y + 1 + i, l); }
            self.buttons(x, y + h - 3, w - 4, labels, sel);
            io::flush();
            match self.keys.next() {
                Key::Left | Key::Char('h') => sel = sel.saturating_sub(1),
                Key::Right | Key::Tab | Key::Char('l') => sel = (sel + 1) % labels.len(),
                Key::Enter | Key::Char(' ') => return sel,
                Key::Esc => return labels.len() - 1,
                _ => {}
            }
        }
    }

    /// Menu: returns Some(index) or None on cancel.
    pub fn menu(&mut self, title: &str, text: &str, items: &[(String, String)], start: usize) -> Option<usize> {
        let w = (self.cols * 3 / 4).clamp(50, 90);
        let lines = Self::wrap(text, w - 6);
        let visible = items.len().min(self.rows.saturating_sub(lines.len() + 12)).max(3);
        let h = lines.len() + visible + 7;
        let mut sel = start.min(items.len().saturating_sub(1)); let mut top = 0; let mut btn = 0;
        let kw = items.iter().map(|i| i.0.chars().count()).max().unwrap_or(4) + 2;
        loop {
            let (x, y) = self.dialog(w, h, title);
            for (i, l) in lines.iter().enumerate() { self.text_at(x + 1, y + 1 + i, l); }
            if sel < top { top = sel; } if sel >= top + visible { top = sel + 1 - visible; }
            let ly = y + lines.len() + 2;
            for r in 0..visible {
                let Some((k, d)) = items.get(top + r) else { break };
                let style = if top + r == sel { SEL } else { DLG };
                let row = format!(" {:<kw$}{}", k, d, kw = kw);
                let row: String = row.chars().take(w - 8).collect();
                print!("\x1b[{};{}H{}{:<width$}", ly + r + 1, x + 3, style, row, width = w - 8);
            }
            self.buttons(x, y + h - 3, w - 4, &["OK", "Back"], btn);
            io::flush();
            match self.keys.next() {
                Key::Up | Key::Char('k') => sel = sel.saturating_sub(1),
                Key::Down | Key::Char('j') => if sel + 1 < items.len() { sel += 1 },
                Key::Home => sel = 0, Key::End => sel = items.len() - 1,
                Key::Tab | Key::Left | Key::Right => btn ^= 1,
                Key::Enter => return if btn == 0 { Some(sel) } else { None },
                Key::Esc => return None,
                Key::Char(c) => { if let Some(i) = items.iter().position(|it| it.0.to_lowercase().starts_with(c.to_ascii_lowercase())) { sel = i; } }
                _ => {}
            }
        }
    }

    /// Text input; `secret` masks the characters. None = cancelled.
    pub fn input(&mut self, title: &str, text: &str, initial: &str, secret: bool) -> Option<String> {
        let w = (self.cols * 2 / 3).clamp(44, 76);
        let lines = Self::wrap(text, w - 6);
        let h = lines.len() + 8;
        let mut val: Vec<char> = initial.chars().collect();
        let mut btn = 0;
        loop {
            let (x, y) = self.dialog(w, h, title);
            for (i, l) in lines.iter().enumerate() { self.text_at(x + 1, y + 1 + i, l); }
            let fw = w - 8;
            let shown: String = if secret { "•".repeat(val.len()) } else { val.iter().collect() };
            let shown: String = shown.chars().rev().take(fw - 1).collect::<Vec<_>>().into_iter().rev().collect();
            print!("\x1b[{};{}H{}{:<fw$}", y + lines.len() + 3, x + 3, FIELD, format!("{}█", shown), fw = fw);
            self.buttons(x, y + h - 3, w - 4, &["OK", "Back"], btn);
            io::flush();
            match self.keys.next() {
                Key::Char(c) => val.push(c),
                Key::Backspace => { val.pop(); }
                Key::Ctrl(b'u') => val.clear(),
                Key::Tab => btn ^= 1,
                Key::Enter => return if btn == 0 { Some(val.iter().collect()) } else { None },
                Key::Esc => return None,
                _ => {}
            }
        }
    }

    pub fn progress(&self, title: &str, step: &str, pct: usize, log: &[String]) {
        let w = (self.cols * 3 / 4).clamp(50, 90);
        let h = 10 + log.len().min(6);
        let (x, y) = self.dialog(w, h, title);
        self.text_at(x + 1, y + 1, &format!("{:<width$}", step, width = w - 6));
        let bw = w - 14;
        let filled = bw * pct.min(100) / 100;
        print!("\x1b[{};{}H\x1b[1;97;42m{}\x1b[0;30;47m{}\x1b[0;30;47m {:>3}%", y + 4, x + 2, " ".repeat(filled), "░".repeat(bw - filled), pct.min(100));
        for (i, l) in log.iter().rev().take(6).collect::<Vec<_>>().into_iter().rev().enumerate() {
            let l: String = l.chars().take(w - 6).collect();
            print!("\x1b[{};{}H\x1b[0;90;47m{:<width$}", y + 6 + i + 1, x + 2, l, width = w - 6);
        }
        io::flush();
    }
}

/// Time zone picker: region, then zone (zone.tab with country names); "UTC" first.
pub fn zone_menu(t: &mut Tui, cur: &str) -> Option<String> {
    let zones = crate::time::zones();
    let countries = crate::time::countries();
    let mut regions: Vec<String> = Vec::new();
    for (z, _, _) in &zones { let r = z.split('/').next().unwrap_or("").to_string(); if !regions.contains(&r) { regions.push(r); } }
    let mut items: Vec<(String, String)> = alloc::vec![(String::from("UTC"), String::from("Coordinated Universal Time"))];
    items.extend(regions.iter().map(|r| (r.clone(), String::new())));
    loop {
        let start = items.iter().position(|(r, _)| cur.starts_with(r.as_str())).unwrap_or(0);
        let r = t.menu("Time zone", "Select a region:", &items, start)?;
        if r == 0 { return Some(String::from("UTC")); }
        let reg = &items[r].0;
        let list: Vec<(String, String)> = zones.iter().filter(|(z, _, _)| z.starts_with(&alloc::format!("{}/", reg))).map(|(z, cc, c)| {
            let country = countries.iter().find(|(k, _)| k == cc).map(|(_, n)| n.as_str()).unwrap_or(cc);
            (z[reg.len() + 1..].to_string(), if c.is_empty() { country.to_string() } else { alloc::format!("{} — {}", country, c) })
        }).collect();
        let start = list.iter().position(|(z, _)| cur.ends_with(z.as_str())).unwrap_or(0);
        if let Some(i) = t.menu("Time zone", &alloc::format!("Select a zone in {}:", reg), &list, start) {
            return Some(alloc::format!("{}/{}", reg, list[i].0));
        }
    }
}
