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
