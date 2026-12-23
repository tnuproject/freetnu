//! What the installed system consists of: which profile, roles and applications
//! are complete on this medium, what is downloaded now and what is left to its
//! first boot (tnu-setup firstboot).
use tnu::prelude::*;
use tnu::setup::{self, Fail, Kind, Opts, Pkgs, State};
use tnu::{fs, sys, util};
use crate::config::Config;

pub struct Target {
    /// everything that was chosen
    pub want: State,
    /// the part of it this medium carries: how the first boot starts
    pub state: State,
    /// lines of /etc/freetnu/firstboot
    pub queue: Vec<String>,
    /// packages that are not on this medium
    pub missing: Vec<String>,
    /// services of the live system that the installed one does not start (yet)
    pub off: Vec<String>,
    /// `22/tcp`...
    pub ports: Vec<String>,
}

/// The profile meant by the configuration.
pub fn profile(c: &Config) -> String { if c.profile == "keep" { State::current().profile } else { c.profile.clone() } }

/// Roles when none were named: those of the medium, or the usual ones of a server.
pub fn default_roles(profile: &str, live: &State) -> Vec<String> {
    if live.profile == profile { return live.roles.clone(); }
    if profile != "server" { return Vec::new(); }
    setup::items(Kind::Role).into_iter().filter(|r| r.default).map(|r| r.id).collect()
}

pub const SSH: &str = "ssh";

pub fn target(c: &Config) -> Result<Target, String> {
    let live = State::current();
    let pk = Pkgs::load();
    let profile = profile(c);
    let roles = c.roles.clone().unwrap_or_else(|| default_roles(&profile, &live));
    let base: Vec<String> = if profile == "desktop" { setup::items(Kind::App).into_iter().filter(|a| a.base).map(|a| a.id).collect() } else { Vec::new() };
    let same = live.profile == profile;
    let mut want = State { profile: profile.clone(), roles, apps: c.apps.clone(), removed: Vec::new() };
    // the medium's own applications come first in the list, as on the medium
    if profile == "desktop" { let own = if same { live.apps.clone() } else { base.clone() }; for a in own.into_iter().rev() { if !want.apps.contains(&a) { want.apps.insert(0, a); } } }
    setup::check(&want)?;
    let ssh = want.roles.iter().any(|r| r == SSH);
    if ssh && !c.ssh_password && c.ssh_keys.is_empty() { return Err(String::from("ssh_password=no without an ssh_key: nobody could log in over SSH")); }
    if c.autologin && profile != "desktop" { return Err(String::from("autologin=yes: only the desktop logs in automatically")); }

    let have = |k: Kind, id: &String| setup::items(k).iter().any(|i| i.id == *id && pk.has_all(&i.packages));
    let whole = same || profile == "minimal";
    let state = State {
        profile: if whole { profile.clone() } else { String::from("minimal") },
        roles: want.roles.iter().filter(|r| live.roles.contains(r)).cloned().collect(),
        apps: want.apps.iter().filter(|a| live.apps.contains(a) && have(Kind::App, a)).cloned().collect(),
        removed: Vec::new(),
    };
    let mut queue = Vec::new();
    if !whole { queue.push(format!("profile {}", profile)); }
    queue.extend(want.roles.iter().filter(|r| !state.roles.contains(r)).map(|r| format!("role {}", r)));
    // the profile brings its base applications itself, and leaves out what no repository has
    queue.extend(want.apps.iter().filter(|a| !state.apps.contains(a) && (c.apps.contains(a) || same) && (whole || !base.contains(a))).map(|a| format!("app {}", a)));
    queue.extend(c.gpu_packages.iter().filter(|p| !pk.installed.contains_key(*p)).map(|p| format!("pkg {}", p)));
    if c.repo { queue.push(String::from("mirror")); }
    if c.src { queue.push(String::from("src")); }

    let mut missing: Vec<String> = Vec::new();
    for p in want.parts().into_iter().flat_map(|(_, i)| i.packages).chain(c.gpu_packages.iter().cloned()) { if !pk.installed.contains_key(&p) && !missing.contains(&p) { missing.push(p); } }
    let services = |s: &State| -> Vec<String> { s.parts().into_iter().flat_map(|(_, i)| i.services).collect() };
    let on = services(&state);
    let mut off: Vec<String> = services(&live).into_iter().chain(services(&want)).filter(|s| !on.contains(s)).collect();
    off.sort();
    off.dedup();
    let mut ports: Vec<String> = Vec::new();
    for p in want.parts().into_iter().flat_map(|(_, i)| i.ports) { if !ports.contains(&p) { ports.push(p); } }
    Ok(Target { want, state, queue, missing, off, ports })
}

/// What the package manager says while the installer runs.
pub const LOG: &str = "/var/log/sysinstall-packages.log";

/// Bring the missing packages into the live system, if the network and the
/// memory allow it, so that the installed system is complete at once. The
/// string says what was left to the first boot, and why.
pub fn complete(c: &Config, t: &Target, say: &dyn Fn(&str)) -> Result<Option<String>, String> {
    if t.missing.is_empty() { return Ok(None); }
    let later = |why: &str| Ok(Some(format!("{}: the first boot of the installed system downloads the missing packages", why)));
    let o = Opts { yes: true, progress: Some(say), log: Some(LOG), ..Opts::default() };
    if !setup::has_network() { return later("No network connection"); }
    say("reading the package lists");
    if !setup::update(&o) { return later("The package lists could not be read"); }
    let pk = Pkgs::load();
    let mut want = t.want.clone();
    let named = |a: &String| c.apps.contains(a);
    let apps = setup::items(Kind::App);
    want.apps.retain(|a| named(a) || apps.iter().any(|i| i.id == *a && pk.missing(&i.packages).is_ok()));
    let names: Vec<String> = want.parts().into_iter().flat_map(|(_, i)| i.packages).chain(c.gpu_packages.iter().cloned()).collect();
    let all = pk.missing(&names).map_err(|p| format!("no repository has the package {}, which is needed for this selection", p))?;
    if all.is_empty() { return Ok(None); }
    let need: u64 = all.iter().filter_map(|n| pk.avail.get(n)).map(|p| p.size + p.disk).sum();
    // the root of the live system is memory; the rest is for the installation itself
    let free = sys::sysinfo().free_kb << 10;
    if need + (384 << 20) > free { return later(&format!("Not enough memory to download {} now", util::human_size(need))); }
    let r = setup::unpack(&want, &c.gpu_packages, &pk, &o);
    let _ = fs::remove_all("/var/tpkg/cache");
    let _ = fs::mkdir_p("/var/tpkg/cache", 0o755);
    match r {
        Ok(()) => Ok(None),
        Err(Fail::Later(e)) => later(&e),
        Err(e) => Err(format!("{} (see {})", e.text(), LOG)),
    }
}
