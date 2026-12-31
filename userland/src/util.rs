//! Small shared helpers.
use alloc::string::String;

pub fn human_size(b: u64) -> String {
    const U: [&str; 6] = ["B", "K", "M", "G", "T", "P"];
    let mut v = b as f64; let mut i = 0;
    while v >= 1024.0 && i < 5 { v /= 1024.0; i += 1; }
    if i == 0 { alloc::format!("{}{}", b, U[0]) } else if v < 10.0 { alloc::format!("{:.1}{}", v, U[i]) } else { alloc::format!("{:.0}{}", v, U[i]) }
}

/// Compare package versions as pacman does: EPOCH:VERSION-RELEASE, piece by
/// piece, numbers as numbers (1.10 > 1.9) and letters below them (1.0rc1 < 1.0).
pub fn vercmp(a: &str, b: &str) -> core::cmp::Ordering {
    use core::cmp::Ordering::*;
    let epoch = |v: &str| -> (u64, String) { match v.split_once(':') { Some((e, r)) if e.bytes().all(|c| c.is_ascii_digit()) => (e.parse().unwrap_or(0), r.into()), _ => (0, v.into()) } };
    let ((ea, a), (eb, b)) = (epoch(a), epoch(b));
    let parts = |v: &str| -> (String, Option<String>) { match v.rsplit_once('-') { Some((v, r)) => (v.into(), Some(r.into())), None => (v.into(), None) } };
    let ((va, ra), (vb, rb)) = (parts(&a), parts(&b));
    ea.cmp(&eb).then_with(|| pieces(&va, &vb)).then_with(|| match (ra, rb) { (Some(x), Some(y)) => pieces(&x, &y), _ => Equal })
}
fn pieces(a: &str, b: &str) -> core::cmp::Ordering {
    use core::cmp::Ordering::*;
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        let gap = |s: &[u8]| s.iter().take_while(|c| !c.is_ascii_alphanumeric()).count();
        let (ga, gb) = (gap(a), gap(b));
        a = &a[ga..]; b = &b[gb..];
        if a.is_empty() || b.is_empty() { break; }
        if ga != gb { return ga.cmp(&gb); }
        let digits = a[0].is_ascii_digit();
        let run = |s: &[u8]| s.iter().take_while(|c| if digits { c.is_ascii_digit() } else { c.is_ascii_alphabetic() }).count();
        let (na, nb) = (run(a), run(b));
        if nb == 0 { return if digits { Greater } else { Less }; }
        let (mut x, mut y) = (&a[..na], &b[..nb]);
        if digits { while x.first() == Some(&b'0') { x = &x[1..]; } while y.first() == Some(&b'0') { y = &y[1..]; } if x.len() != y.len() { return x.len().cmp(&y.len()); } }
        match x.cmp(y) { Equal => {} o => return o }
        a = &a[na..]; b = &b[nb..];
    }
    // what goes on with letters is the older one (1.0 is newer than 1.0rc1)
    match (a.first(), b.first()) { (None, None) => Equal, (None, Some(c)) => if c.is_ascii_alphabetic() { Greater } else { Less }, (Some(c), _) => if c.is_ascii_alphabetic() { Less } else { Greater } }
}

pub fn mode_string(mode: u32) -> String {
    let t = match mode & crate::sys::S_IFMT { crate::sys::S_IFDIR => 'd', crate::sys::S_IFLNK => 'l', crate::sys::S_IFCHR => 'c', crate::sys::S_IFIFO => 'p', 0o060000 => 'b', 0o140000 => 's', _ => '-' };
    let mut s = String::new(); s.push(t);
    let bits = [(0o400, 'r'), (0o200, 'w'), (0o100, 'x'), (0o040, 'r'), (0o020, 'w'), (0o010, 'x'), (0o004, 'r'), (0o002, 'w'), (0o001, 'x')];
    for (i, (b, c)) in bits.iter().enumerate() {
        let on = mode & b != 0;
        let ch = if i == 2 && mode & 0o4000 != 0 { if on { 's' } else { 'S' } }
            else if i == 5 && mode & 0o2000 != 0 { if on { 's' } else { 'S' } }
            else if i == 8 && mode & 0o1000 != 0 { if on { 't' } else { 'T' } }
            else if on { *c } else { '-' };
        s.push(ch);
    }
    s
}

/// Simple glob matching: `*`, `?`, `[abc]`.
pub fn glob_match(pat: &str, s: &str) -> bool {
    let p: alloc::vec::Vec<char> = pat.chars().collect();
    let t: alloc::vec::Vec<char> = s.chars().collect();
    fn m(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|i| m(&p[1..], &t[i..])),
            Some('?') => !t.is_empty() && m(&p[1..], &t[1..]),
            Some('[') => {
                if let Some(end) = p.iter().position(|&c| c == ']') {
                    if t.is_empty() { return false; }
                    let set = &p[1..end];
                    let (neg, set) = if set.first() == Some(&'!') || set.first() == Some(&'^') { (true, &set[1..]) } else { (false, set) };
                    let mut hit = false; let mut i = 0;
                    while i < set.len() {
                        if i + 2 < set.len() && set[i + 1] == '-' { if t[0] >= set[i] && t[0] <= set[i + 2] { hit = true; } i += 3; }
                        else { if t[0] == set[i] { hit = true; } i += 1; }
                    }
                    hit != neg && m(&p[end + 1..], &t[1..])
                } else { !t.is_empty() && t[0] == '[' && m(&p[1..], &t[1..]) }
            }
            Some(c) => !t.is_empty() && t[0] == *c && m(&p[1..], &t[1..]),
        }
    }
    m(&p, &t)
}

/// Number of online CPUs (/sys/devices/system/cpu/online, "0-3" -> 4).
pub fn ncpus() -> usize {
    let t = crate::fs::read_to_string("/sys/devices/system/cpu/online").unwrap_or_default();
    let mut n = 0;
    for part in t.trim().split(',') {
        match part.split_once('-') {
            Some((a, b)) => { if let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) { n += b.saturating_sub(a) + 1; } }
            None => { if part.parse::<usize>().is_ok() { n += 1; } }
        }
    }
    n.max(1)
}
