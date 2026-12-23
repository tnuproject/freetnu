fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg=-T{dir}/linker.ld");
    println!("cargo:rustc-link-arg=-pie");
    println!("cargo:rustc-link-arg=--no-dynamic-linker");
    println!("cargo:rustc-link-arg=-znotext");
    println!("cargo:rustc-link-arg=--build-id=sha1");
    println!("cargo:rerun-if-changed=linker.ld");
    // the build date names the kernel (uname, and the "newest kernel" check
    // of the ISO): refresh it whenever the sources change
    println!("cargo:rerun-if-changed=src");
    let date = std::process::Command::new("date").arg("-u").arg("+%a %b %d %H:%M:%S UTC %Y")
        .output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    let rustc = std::process::Command::new(std::env::var("RUSTC").unwrap_or("rustc".into())).arg("--version")
        .output().ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    println!("cargo:rustc-env=FREETNU_BUILD_DATE={}", date.trim());
    // the release version (uname -r, /etc/issue): FREETNU_VERSION in release
    // builds, else the newest release tag, like tools/build_rootfs.py
    println!("cargo:rerun-if-env-changed=FREETNU_VERSION");
    let ver = std::env::var("FREETNU_VERSION").ok().filter(|v| !v.is_empty()).or_else(|| {
        std::process::Command::new("git").args(["describe", "--tags", "--abbrev=0"]).current_dir(&dir).output().ok()
            .and_then(|o| String::from_utf8(o.stdout).ok()).map(|t| t.trim().trim_start_matches('v').to_string())
            .filter(|t| t.split('.').count() == 3 && t.split('.').all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit())))
    }).unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=FREETNU_RELEASE={}", ver);
    println!("cargo:rustc-env=FREETNU_RUSTC={}", rustc.trim());
}
