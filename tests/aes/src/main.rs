// The kernel's AES against values of openssl (tests/aes/run.sh gives them).
extern crate alloc;
#[path = "../../../kernel/src/drivers/block/aes.rs"]
mod aes;
fn hex(s: &str) -> Vec<u8> { (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect() }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "sha" { let h: String = aes::sha256(&hex(&a[2])).iter().map(|b| format!("{:02x}", b)).collect(); assert!(h == a[3], "sha256 wrong"); return; }
    let (key, iv, plain, want) = (hex(&a[2]), hex(&a[3]), hex(&a[4]), hex(&a[5]));
    let iv: [u8; 16] = iv.try_into().unwrap();
    #[cfg(target_arch = "x86_64")] let ways = if std::is_x86_feature_detected!("aes") { vec![false, true] } else { vec![false] };
    #[cfg(not(target_arch = "x86_64"))] let ways = vec![false];
    for ni in ways {
        let mut d = plain.clone();
        let both = |d: &mut Vec<u8>, dec: bool| if a[1] == "xts" {
            let (k, t) = key.split_at(key.len() / 2);
            let mut tw = iv; aes::Aes::new(t, ni).unwrap().block(&mut tw, false);
            aes::xts(&aes::Aes::new(k, ni).unwrap(), tw, d, dec);
        } else { aes::cbc(&aes::Aes::new(&key, ni).unwrap(), iv, d, dec) };
        both(&mut d, false);
        assert!(d == want, "{} {} bits, ni {}: wrong", a[1], key.len() * 8, ni);
        both(&mut d, true);
        assert!(d == plain, "{} {} bits, ni {}: does not come back", a[1], key.len() * 8, ni);
    }
}
