//! Where applications live: one directory each in /apps, their commands linked
//! into /apps/.bin. Until 0.5 the place was called /Applications; that name
//! stays as a link, for scripts and for the lists of files tpkg wrote then.
use crate::{fs, sys};

pub const DIR: &str = "/apps";
pub const OLD: &str = "/Applications";

/// Bring a system that was installed with the old name to the new one. Cheap
/// when there is nothing to do; asked by bootd at every start and by tpkg.
pub fn migrate() -> bool {
    let is = |p: &str| sys::lstat(p).ok();
    let moved = is(OLD).is_some_and(|s| s.is_dir()) && {
        // 0.5.6 had the new name as a link to the old one
        if is(DIR).is_some_and(|s| s.is_link()) { sys::unlink(DIR); }
        match is(DIR) {
            None => sys::rename(OLD, DIR) >= 0,
            // both are there (somebody made one by hand): what is only in the old one goes over
            Some(_) => {
                for sub in ["/.bin", ""] {
                    for e in fs::read_dir(&alloc::format!("{OLD}{sub}")).unwrap_or_default() {
                        let to = alloc::format!("{DIR}{sub}/{}", e.name);
                        if is(&to).is_none() { sys::rename(&alloc::format!("{OLD}{sub}/{}", e.name), &to); }
                    }
                }
                sys::rmdir(&alloc::format!("{OLD}/.bin"));
                sys::rmdir(OLD) >= 0
            }
        }
    };
    if is(DIR).is_none() { let _ = fs::mkdir_p("/apps/.bin", 0o755); }
    if is(OLD).is_none() { sys::symlink("apps", OLD); }
    moved
}
