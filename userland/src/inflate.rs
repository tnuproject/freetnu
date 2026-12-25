//! gzip / zlib decompression (wraps miniz_oxide).
use alloc::vec::Vec;

pub fn is_gzip(d: &[u8]) -> bool { d.len() > 18 && d[0] == 0x1f && d[1] == 0x8b }

/// Decompress a (possibly multi-member) gzip stream.
pub fn gunzip(d: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 18 <= d.len() && d[pos] == 0x1f && d[pos + 1] == 0x8b {
        if d[pos + 2] != 8 { return Err("unsupported gzip method"); }
        let flg = d[pos + 3];
        let mut i = pos + 10;
        if flg & 4 != 0 { if i + 2 > d.len() { return Err("truncated gzip"); } i += 2 + u16::from_le_bytes([d[i], d[i + 1]]) as usize; }
        if flg & 8 != 0 { while i < d.len() && d[i] != 0 { i += 1; } i += 1; }
        if flg & 16 != 0 { while i < d.len() && d[i] != 0 { i += 1; } i += 1; }
        if flg & 2 != 0 { i += 2; }
        if i >= d.len() { return Err("truncated gzip"); }
        let mut st = miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Raw);
        let mut buf = alloc::vec![0u8; 1 << 20];
        let mut inp = &d[i..];
        let mut consumed = 0;
        loop {
            let r = miniz_oxide::inflate::stream::inflate(&mut st, inp, &mut buf, miniz_oxide::MZFlush::None);
            out.extend_from_slice(&buf[..r.bytes_written]);
            inp = &inp[r.bytes_consumed..];
            consumed += r.bytes_consumed;
            match r.status {
                Ok(miniz_oxide::MZStatus::StreamEnd) => break,
                Ok(_) => { if r.bytes_consumed == 0 && r.bytes_written == 0 { return Err("truncated deflate stream"); } }
                Err(_) => return Err("corrupt deflate stream"),
            }
        }
        pos = i + consumed + 8;
    }
    if out.is_empty() && !d.is_empty() { return Err("not a gzip stream"); }
    Ok(out)
}

/// Where the pieces of an archive come from.
pub trait Source { /** 0: that was all */ fn read(&mut self, b: &mut [u8]) -> Result<usize, &'static str>; }
impl Source for &[u8] { fn read(&mut self, b: &mut [u8]) -> Result<usize, &'static str> { let n = b.len().min(self.len()); b[..n].copy_from_slice(&self[..n]); *self = &self[n..]; Ok(n) } }

/// A file, unpacked if it is a gzip stream, a piece at a time: a package can
/// be larger than the memory.
pub struct Reader { file: crate::fs::File, inp: Vec<u8>, at: usize, end: usize, eof: bool, st: Option<alloc::boxed::Box<miniz_oxide::inflate::stream::InflateState>>, plain: bool, over: bool }
impl Reader {
    pub fn open(path: &str) -> Result<Reader, &'static str> {
        let mut r = Reader { file: crate::fs::File::open(path).map_err(crate::sys::strerror)?, inp: alloc::vec![0u8; 1 << 18], at: 0, end: 0, eof: false, st: None, plain: false, over: false };
        r.fill()?; r.plain = !(r.end > 18 && r.inp[0] == 0x1f && r.inp[1] == 0x8b); Ok(r)
    }
    fn fill(&mut self) -> Result<(), &'static str> {
        if self.at < self.end || self.eof { return Ok(()); }
        let n = crate::sys::read(self.file.fd, &mut self.inp); if n < 0 { return Err(crate::sys::strerror(n as i64)); }
        self.at = 0; self.end = n as usize; self.eof = n == 0; Ok(())
    }
    fn byte(&mut self) -> Result<Option<u8>, &'static str> { self.fill()?; if self.at == self.end { return Ok(None); } self.at += 1; Ok(Some(self.inp[self.at - 1])) }
    fn need(&mut self) -> Result<u8, &'static str> { self.byte()?.ok_or("truncated gzip") }
    /// The head of the next member; false: there is none.
    fn head(&mut self) -> Result<bool, &'static str> {
        if self.byte()? != Some(0x1f) || self.byte()? != Some(0x8b) { return Ok(false); }
        if self.need()? != 8 { return Err("unsupported gzip method"); }
        let flg = self.need()?; for _ in 0..6 { self.need()?; }
        if flg & 4 != 0 { let n = self.need()? as usize | (self.need()? as usize) << 8; for _ in 0..n { self.need()?; } }
        for k in [8, 16] { if flg & k != 0 { while self.need()? != 0 {} } }
        if flg & 2 != 0 { self.need()?; self.need()?; }
        Ok(true)
    }
}
impl Source for Reader {
    fn read(&mut self, b: &mut [u8]) -> Result<usize, &'static str> {
        if b.is_empty() || self.over { return Ok(0); }
        if self.plain { self.fill()?; let n = b.len().min(self.end - self.at); b[..n].copy_from_slice(&self.inp[self.at..self.at + n]); self.at += n; return Ok(n); }
        loop {
            if self.st.is_none() { if !self.head()? { self.over = true; return Ok(0); } self.st = Some(miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Raw)); }
            self.fill()?;
            let r = miniz_oxide::inflate::stream::inflate(self.st.as_mut().unwrap(), &self.inp[self.at..self.end], b, miniz_oxide::MZFlush::None);
            self.at += r.bytes_consumed;
            match r.status {
                Ok(miniz_oxide::MZStatus::StreamEnd) => { self.st = None; for _ in 0..8 { self.need()?; } }
                Ok(_) => if r.bytes_consumed == 0 && r.bytes_written == 0 && self.eof { return Err("truncated deflate stream"); },
                Err(miniz_oxide::MZError::Buf) if !self.eof => {}
                Err(_) => return Err(if self.eof { "truncated deflate stream" } else { "corrupt deflate stream" }),
            }
            if r.bytes_written > 0 { return Ok(r.bytes_written); }
        }
    }
}
