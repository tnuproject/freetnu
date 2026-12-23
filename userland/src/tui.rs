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

/// One line of a check list (`Tui::checklist`).
#[derive(Clone, Default)]
pub struct Check {
    pub label: String,
    /// right-aligned remark (a size, "installed")
    pub note: String,
    /// shown below the list while the line is selected; any length
    pub detail: String,
    pub on: bool,
    /// why this line cannot be changed; it keeps its value and is drawn grey
    pub locked: Option<String>,
}
impl Check {
    pub fn new(label: &str, note: &str, detail: &str, on: bool) -> Self {
        Check { label: String::from(label), note: String::from(note), detail: String::from(detail), on, locked: None }
    }
}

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
        let w = self.cols.saturating_sub(12).clamp(40, 76);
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
                Key::Esc | Key::Eof => return labels.len() - 1,
                _ => {}
            }
        }
    }

    /// Menu: returns Some(index) or None on cancel.
    pub fn menu(&mut self, title: &str, text: &str, items: &[(String, String)], start: usize) -> Option<usize> {
        let w = self.cols.saturating_sub(6).clamp(50, 90);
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
            // more lines above / below
            if top > 0 { self.text_at(x + w - 5, ly, "↑"); }
            if top + visible < items.len() { self.text_at(x + w - 5, ly + visible - 1, "↓"); }
            self.buttons(x, y + h - 3, w - 4, &["OK", "Back"], btn);
            io::flush();
            match self.keys.next() {
                Key::Up | Key::Char('k') => sel = sel.saturating_sub(1),
                Key::Down | Key::Char('j') => if sel + 1 < items.len() { sel += 1 },
                Key::Home => sel = 0, Key::End => sel = items.len() - 1,
                Key::Tab | Key::Left | Key::Right => btn ^= 1,
                Key::Enter => return if btn == 0 { Some(sel) } else { None },
                Key::Esc | Key::Eof => return None,
                Key::PageUp => sel = sel.saturating_sub(visible),
                Key::PageDown => sel = (sel + visible).min(items.len().saturating_sub(1)),
                Key::Char(c) => {
                    // the next line starting with that letter, going round
                    let n = items.len();
                    if let Some(i) = (1..=n).map(|d| (sel + d) % n.max(1)).find(|i| items[*i].0.to_lowercase().starts_with(c.to_ascii_lowercase())) { sel = i; }
                }
                _ => {}
            }
        }
    }

    /// Check list: Space toggles the selected line, Enter confirms, arrows,
    /// PgUp/PgDn, Home/End and the first letter move. Returns true when
    /// confirmed (the choices are in `items`), false on Back; then `items`
    /// is as it was.
    pub fn checklist(&mut self, title: &str, text: &str, items: &mut [Check]) -> bool {
        const DETAIL: usize = 3;
        let before: Vec<bool> = items.iter().map(|i| i.on).collect();
        let w = (self.cols.saturating_sub(4)).clamp(50, 96);
        let lines = Self::wrap(text, w - 6);
        // frame, text, blank, list, separator, detail, blank, buttons
        let fixed = lines.len() + DETAIL + 7;
        let visible = items.len().min(self.rows.saturating_sub(fixed + 4)).max(3);
        let h = fixed + visible;
        let iw = w - 8;
        let (mut sel, mut top, mut btn) = (0usize, 0usize, 0usize);
        let clip = |s: &str, n: usize| -> String {
            if s.chars().count() <= n { return String::from(s); }
            s.chars().take(n.saturating_sub(1)).chain(['…']).collect()
        };
        loop {
            let (x, y) = self.dialog(w, h, title);
            for (i, l) in lines.iter().enumerate() { self.text_at(x + 1, y + i, l); }
            if sel < top { top = sel; } if sel >= top + visible { top = sel + 1 - visible; }
            let ly = y + lines.len() + 1;
            for r in 0..visible {
                let Some(it) = items.get(top + r) else { break };
                let style = if top + r == sel { SEL } else if it.locked.is_some() { "\x1b[0;90;47m" } else { DLG };
                let note = clip(&it.note, iw / 3);
                let lw = iw - note.chars().count() - 7;
                print!("\x1b[{};{}H{} [{}] {:<lw$} {} ", ly + r + 1, x + 3, style, if it.on { 'x' } else { ' ' }, clip(&it.label, lw), note, lw = lw);
            }
            // more lines above / below
            let more = |up: bool| if up { top > 0 } else { top + visible < items.len() };
            if more(true) { self.text_at(x + w - 5, ly, "↑"); }
            if more(false) { self.text_at(x + w - 5, ly + visible - 1, "↓"); }
            let dy = ly + visible;
            self.text_at(x + 1, dy, &format!("{}{:>c$}", "─".repeat(iw - 8), format!("{}/{}", (sel + 1).min(items.len()), items.len()), c = 8));
            if let Some(it) = items.get(sel) {
                let d = match &it.locked { Some(why) => format!("{} ({})", it.detail, why), None => it.detail.clone() };
                let mut d = Self::wrap(&d, iw);
                if d.len() > DETAIL { d.truncate(DETAIL); let l = d[DETAIL - 1].clone(); d[DETAIL - 1] = clip(&format!("{} …", l), iw); }
                for (i, l) in d.iter().enumerate() { self.text_at(x + 1, dy + 1 + i, l); }
            }
            self.buttons(x, y + h - 3, w - 4, &["OK", "Back"], btn);
            io::flush();
            match self.keys.next() {
                Key::Up | Key::Char('k') => sel = sel.saturating_sub(1),
                Key::Down | Key::Char('j') => if sel + 1 < items.len() { sel += 1 },
                Key::PageUp => sel = sel.saturating_sub(visible),
                Key::PageDown => sel = (sel + visible).min(items.len().saturating_sub(1)),
                Key::Home => sel = 0, Key::End => sel = items.len().saturating_sub(1),
                Key::Char(' ') => if let Some(it) = items.get_mut(sel) { if it.locked.is_none() { it.on = !it.on; } },
                Key::Tab | Key::Left | Key::Right => btn ^= 1,
                Key::Enter if btn == 0 => return true,
                Key::Enter | Key::Esc | Key::Eof => { for (it, on) in items.iter_mut().zip(before) { it.on = on; } return false; }
                Key::Char(c) => {
                    // the next line starting with that letter, going round
                    let n = items.len();
                    let hit = |i: &usize| items[*i].label.to_lowercase().starts_with(c.to_ascii_lowercase());
                    if let Some(i) = (1..=n).map(|d| (sel + d) % n.max(1)).find(hit) { sel = i; }
                }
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
            // a pasted text (an SSH key) is drawn once, not once per character
            if self.keys.pending() { if self.edit(&mut val) { continue; } }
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
                Key::Esc | Key::Eof => return None,
                _ => {}
            }
        }
    }

    /// Take the waiting characters into `val`; false at anything else.
    fn edit(&mut self, val: &mut Vec<char>) -> bool {
        let mut any = false;
        while self.keys.plain() { if let Key::Char(c) = self.keys.next() { val.push(c); any = true; } }
        any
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
