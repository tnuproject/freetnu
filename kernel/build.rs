use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let arm = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64");
    compat::build(Path::new(&dir), arm);
    // one linker script for all; only the first lines differ
    let out = std::env::var("OUT_DIR").unwrap();
    let script = std::fs::read_to_string("linker.ld").unwrap();
    let script = if arm { script.replace("elf64-x86-64", "elf64-littleaarch64").replace("ENTRY(kmain)", "ENTRY(start)") } else { script };
    std::fs::write(Path::new(&out).join("linker.ld"), script).unwrap();
    println!("cargo:rustc-link-arg=-T{out}/linker.ld");
    if arm { println!("cargo:rustc-link-arg=-zmax-page-size=4096"); }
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
            // (v0.6.1, and base-0.6.1-1: what a system made from FreeTNU is built on)
            .and_then(|o| String::from_utf8(o.stdout).ok()).and_then(|t| t.trim().split(['v', '-']).find(|t| t.split('.').count() == 3 && t.split('.').all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit()))).map(String::from))
    }).unwrap_or_else(|| {
        println!("cargo:warning=no tag says which version this is (FREETNU_VERSION=0.6.1): the kernel calls itself 0.1.0");
        std::env::var("CARGO_PKG_VERSION").unwrap()
    });
    println!("cargo:rustc-env=FREETNU_RELEASE={}", ver);
    // the release of NVIDIA's driver sources: its libraries must be the same
    println!("cargo:rerun-if-changed=compat/nvidia/version.mk");
    let nv = std::fs::read_to_string("compat/nvidia/version.mk").unwrap_or_default();
    let nv = nv.lines().find_map(|l| l.strip_prefix("NVIDIA_VERSION = ")).unwrap_or("none");
    println!("cargo:rustc-env=NVIDIA_VERSION={}", nv.trim());
    println!("cargo:rustc-env=FREETNU_RUSTC={}", rustc.trim());
}

/// The C part of the kernel: OpenBSD's code in compat/bsd and the glue that
/// carries it (compat/bsd/README.md). Every file becomes one object in
/// OUT_DIR, compiled again only when it, a header it includes or the flags
/// changed; the objects are linked into the kernel next to the Rust code.
/// Nothing is fetched: the sources are in the repository.
mod compat {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    /// Freestanding ring 0 code that fits the Rust kernel: no red zone (traps
    /// push on the same stack), no vector or x87 registers (they hold the
    /// user's state: the kernel never saves them), position independent (the
    /// kernel is a PIE that Limine loads at a random base), stack canaries
    /// with the kernel's own guard value (OpenBSD's ABI names it
    /// __guard_local; hardening.rs seeds it), no common symbols. The target
    /// is OpenBSD's because its headers ask the compiler what it is.
    const PC: &[&str] = &[
        "--target=x86_64-unknown-openbsd", "-mcmodel=kernel", "-mno-red-zone", "-mno-sse", "-mno-sse2", "-mno-mmx", "-mno-3dnow", "-mno-avx", "-msoft-float", "-fcf-protection=none", "-mretpoline", "-mretpoline-external-thunk", "-mfunction-return=thunk-extern",
    ];
    /// 64-bit ARM: any since the first, `char` as on x86 (drivers count on it).
    /// Not OpenBSD's target: clang 18 crashes over its stack canaries for ARM.
    /// Those of the plain one are the Rust kernel's.
    const ARM: &[&str] = &[
        "--target=aarch64-unknown-none-elf", "-D__OpenBSD__", "-D__unix__", "-march=armv8-a", "-mgeneral-regs-only", "-mno-outline-atomics", "-mstrict-align", "-fsigned-char", "-mbranch-protection=none",
    ];
    const CFLAGS: &[&str] = &[
        "-c", "-O2", "-ffreestanding", "-fno-builtin", "-nostdinc",
        "-fno-omit-frame-pointer", "-fPIE", "-fvisibility=hidden", "-fno-common", "-fno-strict-aliasing", "-fwrapv", "-fno-delete-null-pointer-checks",
        "-fstack-protector-strong", "-fno-asynchronous-unwind-tables", "-fno-unwind-tables",
        "-ffunction-sections", "-fdata-sections", "-g0",
        "-D_KERNEL", "-DMULTIPROCESSOR", "-DDIAGNOSTIC", "-D__FreeTNU__",
    ];
    /// Our own code must be clean; OpenBSD's is built as OpenBSD builds it.
    const OWN: &[&str] = &["-Wall", "-Wextra", "-Werror", "-Wno-unused-parameter", "-Wno-sign-compare", "-Wno-pointer-sign", "-Wno-missing-field-initializers", "-Wno-address-of-packed-member"];
    const VENDORED: &[&str] = &["-w"];

    fn newer(a: &Path, than: std::time::SystemTime) -> bool {
        a.metadata().and_then(|m| m.modified()).map_or(true, |t| t > than)
    }

    /// Does `obj` have to be made again? Its dependency file (written by the
    /// compiler) lists the source and every header it read.
    fn stale(obj: &Path, cmdline: &str) -> bool {
        let Ok(made) = obj.metadata().and_then(|m| m.modified()) else { return true };
        if std::fs::read_to_string(obj.with_extension("cmd")).ok().as_deref() != Some(cmdline) { return true; }
        let Ok(deps) = std::fs::read_to_string(obj.with_extension("d")) else { return true };
        deps.replace("\\\n", " ").split_whitespace().skip(1).any(|f| newer(Path::new(f), made))
    }

    pub fn build(kernel: &Path, arm: bool) {
        let target = if arm { ARM } else { PC };
        let bsd = kernel.join("compat/bsd");
        if !bsd.join("freetnu").is_dir() { panic!("kernel/compat/bsd is empty: it is a repository of its own (git submodule update --init)"); }
        println!("cargo:rerun-if-changed=compat");
        println!("cargo:rerun-if-env-changed=FREETNU_CC");
        let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("compat");
        std::fs::create_dir_all(&out).unwrap();
        let cc = std::env::var("FREETNU_CC").unwrap_or_else(|_| "clang".into());

        // what to compile: the generated list (tools/bsd_config.py), the
        // generated device table, and all of the glue
        let mut defs: Vec<String> = Vec::new();
        let mut sources: Vec<(PathBuf, bool)> = Vec::new(); // (path, ours)
        let list = std::fs::read_to_string(bsd.join("freetnu/gen/files.list")).expect("compat/bsd/freetnu/gen/files.list (run tools/bsd_config.py)");
        for l in list.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if l.starts_with("-D") { defs.push(l.into()); } else { sources.push((bsd.join(l), false)); }
        }
        sources.push((bsd.join("freetnu/gen/ioconf.c"), true));
        let mut glue: Vec<PathBuf> = std::fs::read_dir(bsd.join("freetnu")).unwrap().filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "c")).collect();
        glue.sort();
        sources.extend(glue.into_iter().map(|p| (p, true)));

        let mut include = vec![bsd.join("freetnu/gen/opt"), bsd.join("freetnu/include"), bsd.clone()];
        if arm { include.insert(0, bsd.join("arm")); }
        let jobs: Vec<(PathBuf, PathBuf, Vec<String>)> = sources.iter().map(|(src, ours)| {
            let rel = src.strip_prefix(&bsd).unwrap().to_string_lossy().replace(['/', '\\'], "_");
            let obj = out.join(&rel).with_extension("o");
            let mut args: Vec<String> = target.iter().chain(CFLAGS).map(|s| s.to_string()).collect();
            args.extend(if *ours { OWN } else { VENDORED }.iter().map(|s| s.to_string()));
            args.extend(defs.iter().cloned());
            for i in &include { args.push(format!("-I{}", i.display())); }
            args.extend(["-MD".into(), "-MF".into(), obj.with_extension("d").display().to_string(), "-o".into(), obj.display().to_string(), src.display().to_string()]);
            (src.clone(), obj, args)
        }).collect();

        let next = AtomicUsize::new(0);
        let errors: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let built = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((src, obj, args)) = jobs.get(i) else { break };
                    let cmdline = format!("{} {}", cc, args.join(" "));
                    if !stale(obj, &cmdline) { continue; }
                    let _ = std::fs::remove_file(obj);
                    match Command::new(&cc).args(args).output() {
                        Ok(o) if o.status.success() => {
                            std::fs::write(obj.with_extension("cmd"), &cmdline).unwrap();
                            built.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(o) => errors.lock().unwrap().push(format!("{}:\n{}", src.display(), String::from_utf8_lossy(&o.stderr))),
                        Err(e) => errors.lock().unwrap().push(format!("cannot run the C compiler `{}` ({}): install clang or set FREETNU_CC", cc, e)),
                    }
                });
            }
        });
        let errors = errors.into_inner().unwrap();
        if !errors.is_empty() {
            for e in errors.iter().take(8) { for l in e.lines().take(40) { println!("cargo:warning={}", l); } }
            panic!("{} C file(s) of compat/bsd did not compile", errors.len());
        }

        // the table of exported symbols (see ksyms.rs): everything global the
        // C code defines, and everything it takes from the Rust kernel
        let mut defined = BTreeSet::new();
        let mut wanted = BTreeSet::new();
        for (_, obj, _) in &jobs { symbols(obj, &mut defined, &mut wanted); }
        for l in std::fs::read_to_string(kernel.join("compat/ksyms.list")).unwrap_or_default().lines().map(str::trim) {
            if !l.is_empty() && !l.starts_with('#') { wanted.insert(l.to_string()); }
        }
        let all: BTreeSet<&String> = defined.iter().chain(wanted.iter()).collect();
        let mut asm = String::from("/* generated by build.rs: the kernel's exported symbols */\n\t.section .ksymtab,\"a\",@progbits\n\t.balign 4\n");
        for (i, s) in all.iter().enumerate() { asm.push_str(&format!("\t.long {s} - ., .Lname{i} - .\n")); }
        asm.push_str("\t.section .ksymstr,\"a\",@progbits\n");
        for (i, s) in all.iter().enumerate() { asm.push_str(&format!(".Lname{i}: .asciz \"{s}\"\n")); }
        let ksyms = out.join("ksyms.S");
        if std::fs::read_to_string(&ksyms).ok().as_deref() != Some(asm.as_str()) { std::fs::write(&ksyms, &asm).unwrap(); }
        let kobj = out.join("ksyms.o");
        if newer(&ksyms, kobj.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH)) {
            let o = Command::new(&cc).args([target[0], "-c", "-o"]).arg(&kobj).arg(&ksyms).output().expect("C compiler");
            if !o.status.success() { panic!("ksyms.S: {}", String::from_utf8_lossy(&o.stderr)); }
        }
        // the objects go to the linker as a response file: there are
        // hundreds of them
        let mut list = String::new();
        for (_, obj, _) in &jobs { list.push_str(&format!("\"{}\"\n", obj.display())); }
        list.push_str(&format!("\"{}\"\n", kobj.display()));
        let rsp = out.join("objects.rsp");
        if std::fs::read_to_string(&rsp).ok().as_deref() != Some(list.as_str()) { std::fs::write(&rsp, &list).unwrap(); }
        println!("cargo:rustc-link-arg=@{}", rsp.display());
        let _ = (built, BTreeMap::<u8, u8>::new());
    }

    /// The global symbols an ELF64 object defines and the ones it needs.
    fn symbols(obj: &Path, defined: &mut BTreeSet<String>, wanted: &mut BTreeSet<String>) {
        let b = std::fs::read(obj).unwrap();
        let u16at = |o: usize| u16::from_le_bytes(b[o..o + 2].try_into().unwrap()) as usize;
        let u32at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
        let u64at = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) as usize;
        assert!(&b[..4] == b"\x7fELF" && b[4] == 2, "{}: not an ELF64 object", obj.display());
        let (shoff, shentsize, shnum) = (u64at(0x28), u16at(0x3A), u16at(0x3C));
        for i in 0..shnum {
            let sh = shoff + i * shentsize;
            if u32at(sh + 4) != 2 { continue; } // SHT_SYMTAB
            let (off, size, link, entsize) = (u64at(sh + 0x18), u64at(sh + 0x20), u32at(sh + 0x28), u64at(sh + 0x38));
            let strtab = u64at(shoff + link * shentsize + 0x18);
            for s in (off..off + size).step_by(entsize).skip(1) {
                let (name, info, other, shndx) = (u32at(s), b[s + 4], b[s + 5], u16at(s + 6));
                let (bind, kind) = (info >> 4, info & 15);
                if bind == 0 || kind > 2 || other & 3 == 1 { continue; } // local, section/file, internal
                let n = strtab + name;
                let end = n + b[n..].iter().position(|&c| c == 0).unwrap();
                let name = String::from_utf8_lossy(&b[n..end]).into_owned();
                if name.is_empty() || name.starts_with('.') { continue; }
                if shndx == 0 { wanted.insert(name); } else { defined.insert(name); }
            }
        }
    }
}
