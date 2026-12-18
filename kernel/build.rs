fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg=-T{dir}/linker.ld");
    println!("cargo:rustc-link-arg=-no-pie");
    println!("cargo:rerun-if-changed=linker.ld");
    let date = std::process::Command::new("date").arg("-u").arg("+%a %b %d %H:%M:%S UTC %Y")
        .output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    let rustc = std::process::Command::new(std::env::var("RUSTC").unwrap_or("rustc".into())).arg("--version")
        .output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    println!("cargo:rustc-env=FREETNU_BUILD_DATE={}", date.trim());
    println!("cargo:rustc-env=FREETNU_RUSTC={}", rustc.trim());
}
