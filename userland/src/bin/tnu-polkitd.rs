//! tnu-polkitd: the PolicyKit authority (org.freedesktop.PolicyKit1). Programs
//! that do something for a user as root (KDE's helpers for the battery's charge
//! limit or the user accounts) ask it whether that user may. The answer is in
//! the policy files of the programs (/usr/share/polkit-1/actions): yes, no, or
//! after a password. Who administers the computer is what sudo says
//! (/etc/sudoers, the group wheel); JavaScript rules are not read.
//!
//! The password is not seen here: the desktop's agent asks for it and the
//! setuid helper polkit-agent-helper-1 (tnu-auth) checks it and tells us.
#![no_std]
#![no_main]

use tnu::dbus::{self, asv, s, Bus, Msg, Val};
use tnu::polkit::{self, Action, Rule};
use tnu::prelude::*;
use tnu::sudoers::{self, Right};
use tnu::{env, fs, sys, users};

tnu::entry!(main);

const NAME: &str = "org.freedesktop.PolicyKit1";
const PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const IFACE: &str = "org.freedesktop.PolicyKit1.Authority";
const AGENT: &str = "org.freedesktop.PolicyKit1.AuthenticationAgent";
const FAILED: &str = "org.freedesktop.PolicyKit1.Error.Failed";
const DENIED: &str = "org.freedesktop.PolicyKit1.Error.NotAuthorized";
/// How long an answer with a password counts for the actions that say so.
const KEEP_MS: u64 = 5 * 60 * 1000;

struct Agent { uid: u32, sender: String, path: String }

/// A question that waits for a password.
struct Asked { msg: Msg, uid: u32, action: String, keep: bool, cookie: String, serial: u32, agent: String, cancel: String, may: Vec<u32>, ok: bool }

struct State { actions: Vec<Action>, stamp: (i64, i64), agents: Vec<Agent>, asked: Vec<Asked>, kept: Vec<(u32, String, u64)> }

fn dict(v: &[(&str, &str)]) -> Val { Val::A("{ss}".into(), v.iter().map(|(k, x)| Val::E(Box::new(s(k)), Box::new(s(x)))).collect()) }
fn answer(yes: bool, challenge: bool, details: &[(&str, &str)]) -> Val { Val::R(vec![Val::B(yes), Val::B(challenge), dict(details)]) }

/// User of a process, by its /proc entry.
fn uid_of_pid(pid: u32) -> Option<u32> {
    fs::read_to_string(&format!("/proc/{}/status", pid)).ok()?.lines().find_map(|l| l.strip_prefix("Uid:"))?.split_whitespace().next()?.parse().ok()
}
/// ... if it is still the one that started at `start` (0: not known).
fn uid_of_process(pid: u32, start: u64) -> Option<u32> {
    if start != 0 {
        let t = fs::read_to_string(&format!("/proc/{}/stat", pid)).ok()?;
        let now: u64 = t.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()?;
        if now != start { return None; }
    }
    uid_of_pid(pid)
}

fn number(v: &Val) -> Option<u64> { match v { Val::T(x) => Some(*x), Val::X(x) => Some(*x as u64), Val::V(x) => number(x), _ => v.u32().map(|x| x as u64) } }

/// The user a question is about.
fn subject(bus: &mut Bus, v: &Val) -> Option<u32> {
    let kind = v.items().first()?.str()?;
    let d = v.items().get(1)?;
    match kind {
        "system-bus-name" => { let n = d.get("name")?.str()?.to_string(); bus.uid_of(&n) }
        "unix-process" => uid_of_process(number(d.get("pid")?)? as u32, d.get("start-time").and_then(number).unwrap_or(0)),
        "unix-session" => local_user(bus),
        _ => None,
    }
}

/// The user of the desktop session at this computer.
fn local_user(bus: &mut Bus) -> Option<u32> {
    let m = bus.call_wait("org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "ListSessions", &[])?;
    if m.kind != dbus::RETURN { return None; }
    m.args().first()?.items().iter().find(|x| x.items().get(3).and_then(|v| v.str()).is_some_and(|v| !v.is_empty()))?.items().get(1)?.u32()
}

impl State {
    /// Read the policies again if packages came or went.
    fn refresh(&mut self) -> bool {
        let stamp = sys::stat(polkit::DIR).map_or((0, 0), |s| (s.mtime as i64, s.size as i64));
        if stamp == self.stamp && !self.actions.is_empty() { return false; }
        self.stamp = stamp;
        self.actions = polkit::all();
        true
    }

    fn rule(&self, bus: &mut Bus, a: &Action, uid: u32) -> Rule {
        if local_user(bus) == Some(uid) { a.active } else { a.any }
    }

    fn check(&mut self, bus: &mut Bus, m: &Msg) {
        let a = m.args();
        let (Some(who), Some(id)) = (a.first(), a.get(1).and_then(|x| x.str())) else { return bus.error(m, "org.freedesktop.DBus.Error.InvalidArgs", "wrong arguments") };
        let caller = bus.uid_of(&m.sender);
        let Some(uid) = subject(bus, who) else { return bus.error(m, FAILED, "the subject does not exist (any more)") };
        // what others may do is nobody else's business
        if caller != Some(0) && caller != Some(uid) { return bus.error(m, DENIED, "only root may ask about other users"); }
        self.refresh();
        let Some(action) = self.actions.iter().find(|x| x.id == id).cloned() else { return bus.error(m, FAILED, &format!("Action {} is not registered", id)) };
        if uid == 0 { return bus.reply(m, &[answer(true, false, &[])]); }
        let rule = self.rule(bus, &action, uid);
        let user = users::by_uid(uid);
        let now = sys::clock_monotonic_ms();
        self.kept.retain(|k| k.2 > now);
        let keep = matches!(rule, Rule::OwnKeep | Rule::AdminKeep);
        // an action may stand for others too (one page of settings, one password)
        let implied = |k: &(u32, String, u64)| k.0 == uid && (k.1 == id || self.actions.iter().any(|x| x.id == k.1 && x.notes.iter().any(|(n, v)| n == "org.freedesktop.policykit.imply" && v.split_whitespace().any(|w| w == id))));
        let free = match rule {
            Rule::Yes => true,
            Rule::No => return bus.reply(m, &[answer(false, false, &[])]),
            Rule::Own | Rule::OwnKeep => user.as_ref().is_some_and(|u| !users::has_password(&u.name)),
            Rule::Admin | Rule::AdminKeep => user.as_ref().is_some_and(|u| sudoers::admin(u) == Right::Free),
        };
        if free || self.kept.iter().any(implied) { return bus.reply(m, &[answer(true, false, &[])]); }
        // a password is needed: whose?
        let may: Vec<u32> = match rule {
            Rule::Own | Rule::OwnKeep => vec![uid],
            _ => {
                let mut v: Vec<u32> = users::all().iter().filter(|u| u.uid != 0 && sudoers::admin(u) != Right::No && users::refused(&u.name).is_none()).map(|u| u.uid).collect();
                if v.is_empty() { v.push(0); }
                v.sort_by_key(|u| (*u != uid, *u));
                v
            }
        };
        let details: Vec<(&str, &str)> = if keep { vec![("polkit.retains_authorization_after_challenge", "1")] } else { Vec::new() };
        let agent = self.agents.iter().rev().find(|x| x.uid == uid).map(|x| (x.sender.clone(), x.path.clone()));
        let (Some((to, path)), true) = (agent, a.get(3).and_then(|x| x.u32()).unwrap_or(0) & 1 != 0) else { return bus.reply(m, &[answer(false, true, &details)]) };
        let mut random = [0u8; 16];
        users::random(&mut random);
        if random == [0; 16] { return bus.error(m, FAILED, "no random numbers"); }
        let cookie = random.iter().fold(String::new(), |mut t, b| { t.push_str(&format!("{:02x}", b)); t });
        let mut message = action.message.clone();
        if let Some(d) = a.get(2) { for e in d.items() { if let Val::E(k, v) = e { if let (Some(k), Some(v)) = (k.str(), v.str()) { message = message.replace(&format!("$({})", k), v); } } } }
        let who: Vec<Val> = may.iter().map(|u| Val::R(vec![s("unix-user"), asv(vec![("uid", Val::U(*u))])])).collect();
        let serial = bus.call(&to, &path, AGENT, "BeginAuthentication", &[s(id), s(&message), s(&action.icon), a.get(2).cloned().unwrap_or_else(|| dict(&[])), s(&cookie), Val::A("(sa{sv})".into(), who)]);
        self.asked.push(Asked { msg: m.clone(), uid, action: id.to_string(), keep, cookie, serial, agent: to, cancel: a.get(4).and_then(|x| x.str()).unwrap_or("").to_string(), may, ok: false });
    }

    /// The agent is done with a question: tell who asked.
    fn done(&mut self, bus: &mut Bus, i: usize, dismissed: bool) {
        let q = self.asked.remove(i);
        if q.ok && q.keep { self.kept.push((q.uid, q.action.clone(), sys::clock_monotonic_ms() + KEEP_MS)); }
        let name = users::name_of(q.uid);
        sys::klog(&format!("polkit: {} for {}: {}", q.action, name, if q.ok { "allowed after a password" } else { "refused" }));
        let d: &[(&str, &str)] = if q.ok || !dismissed { &[] } else { &[("polkit.dismissed", "true")] };
        bus.reply(&q.msg, &[answer(q.ok, false, d)]);
    }

    fn handle(&mut self, bus: &mut Bus, m: &Msg) {
        let a = m.args();
        let text = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
        match (m.iface.as_str(), m.member.as_str()) {
            ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, &[]),
            ("org.freedesktop.DBus.Introspectable" | "", "Introspect") => bus.reply(m, &[s(&introspect(&m.path))]),
            ("org.freedesktop.DBus.Properties", "GetAll") => bus.reply(m, &[asv(props())]),
            ("org.freedesktop.DBus.Properties", "Get") => match props().into_iter().find(|p| p.0 == text(1)) {
                Some(p) => bus.reply(m, &[dbus::v(p.1)]),
                None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", "no such property"),
            },
            (_, "CheckAuthorization") => self.check(bus, m),
            (_, "CancelCheckAuthorization") => {
                let id = text(0);
                while let Some(i) = self.asked.iter().position(|q| q.cancel == id && q.msg.sender == m.sender && !id.is_empty()) {
                    let q = self.asked.remove(i);
                    if let Some(g) = self.agents.iter().find(|g| g.sender == q.agent) { let p = g.path.clone(); bus.call(&q.agent, &p, AGENT, "CancelAuthentication", &[s(&q.cookie)]); }
                    bus.error(&q.msg, "org.freedesktop.PolicyKit1.Error.Cancelled", "the question was taken back");
                }
                bus.reply(m, &[]);
            }
            (_, "EnumerateActions") => {
                self.refresh();
                let all = self.actions.iter().map(|x| Val::R(vec![s(&x.id), s(&x.description), s(&x.message), s(&x.vendor), s(&x.url), s(&x.icon), Val::U(x.any.code()), Val::U(x.inactive.code()), Val::U(x.active.code()),
                    dict(&x.notes.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>())])).collect();
                bus.reply(m, &[Val::A("(ssssssuuua{ss})".into(), all)]);
            }
            (_, "RegisterAuthenticationAgent" | "RegisterAuthenticationAgentWithOptions") => {
                let path = text(2);
                match bus.uid_of(&m.sender) {
                    Some(uid) if path.starts_with('/') => {
                        // the newest one is asked, the others stay behind it
                        self.agents.retain(|g| !(g.sender == m.sender && g.path == path));
                        self.agents.push(Agent { uid, sender: m.sender.clone(), path });
                        bus.reply(m, &[]);
                    }
                    _ => bus.error(m, FAILED, "who is asking?"),
                }
            }
            (_, "UnregisterAuthenticationAgent") => { let p = text(1); self.agents.retain(|g| !(g.sender == m.sender && g.path == p)); bus.reply(m, &[]); }
            (_, "AuthenticationAgentResponse2" | "AuthenticationAgentResponse") => {
                // from the setuid helper, after a password that was right
                if bus.uid_of(&m.sender) != Some(0) { return bus.error(m, DENIED, "only root says who a user is"); }
                let k = (m.member == "AuthenticationAgentResponse2") as usize;
                let (cookie, uid) = (text(k), a.get(k + 1).and_then(|x| x.items().get(1)).and_then(|d| d.get("uid")).and_then(|x| x.u32()));
                match self.asked.iter_mut().find(|q| q.cookie == cookie && !cookie.is_empty()) {
                    Some(q) if uid.is_some_and(|u| q.may.contains(&u)) => { q.ok = true; bus.reply(m, &[]); }
                    _ => bus.error(m, FAILED, "nobody asked that"),
                }
            }
            (_, "EnumerateTemporaryAuthorizations") => bus.reply(m, &[Val::A("(ss(sa{sv})tt)".into(), Vec::new())]),
            (_, "RevokeTemporaryAuthorizations" | "RevokeTemporaryAuthorizationById") => { let uid = bus.uid_of(&m.sender); self.kept.retain(|k| Some(k.0) != uid); bus.reply(m, &[]); }
            _ => if !m.no_reply() { bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{}", m.iface, m.member)) },
        }
    }
}

fn props() -> Vec<(&'static str, Val)> { vec![("BackendName", s("tnu-polkitd")), ("BackendVersion", s("125")), ("BackendFeatures", Val::U(1))] }

fn introspect(path: &str) -> String {
    if path != PATH {
        let rest = PATH.strip_prefix(path.trim_end_matches('/')).unwrap_or("").trim_start_matches('/');
        return format!("<node><node name=\"{}\"/></node>", rest.split('/').next().unwrap_or(""));
    }
    let method = |n: &str, i: &str, o: &str| {
        let mut x = format!("<method name=\"{}\">", n);
        for t in i.split_whitespace() { x.push_str(&format!("<arg type=\"{}\" direction=\"in\"/>", t)); }
        for t in o.split_whitespace() { x.push_str(&format!("<arg type=\"{}\" direction=\"out\"/>", t)); }
        x + "</method>"
    };
    format!("<node><interface name=\"{}\">{}{}{}{}{}{}{}{}{}{}{}<signal name=\"Changed\"/><property name=\"BackendName\" type=\"s\" access=\"read\"/><property name=\"BackendVersion\" type=\"s\" access=\"read\"/><property name=\"BackendFeatures\" type=\"u\" access=\"read\"/></interface></node>", IFACE,
        method("CheckAuthorization", "(sa{sv}) s a{ss} u s", "(bba{ss})"), method("CancelCheckAuthorization", "s", ""), method("EnumerateActions", "s", "a(ssssssuuua{ss})"),
        method("RegisterAuthenticationAgent", "(sa{sv}) s s", ""), method("RegisterAuthenticationAgentWithOptions", "(sa{sv}) s s a{sv}", ""), method("UnregisterAuthenticationAgent", "(sa{sv}) s", ""),
        method("AuthenticationAgentResponse", "s (sa{sv})", ""), method("AuthenticationAgentResponse2", "u s (sa{sv})", ""), method("EnumerateTemporaryAuthorizations", "(sa{sv})", "a(ss(sa{sv})tt)"),
        method("RevokeTemporaryAuthorizations", "(sa{sv})", ""), method("RevokeTemporaryAuthorizationById", "s", ""))
}

fn main() -> i32 {
    if env::args().len() > 1 { eprintln!("usage: tnu-polkitd (a system service: svc start polkit)"); return 2; }
    let mut bus = None;
    for _ in 0..150 { match Bus::connect(dbus::SYSTEM_BUS) { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) } }
    let Some(mut bus) = bus else { eprintln!("tnu-polkitd: cannot connect to the system bus"); return 1 };
    if !bus.own(NAME) { eprintln!("tnu-polkitd: cannot own {}", NAME); return 1; }
    bus.add_match("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged'");
    let mut st = State { actions: Vec::new(), stamp: (0, 0), agents: Vec::new(), asked: Vec::new(), kept: Vec::new() };
    st.refresh();
    sys::klog(&format!("tnu-polkitd: {} actions", st.actions.len()));
    loop {
        let m = match bus.recv(-1) { Err(()) => { eprintln!("tnu-polkitd: the system bus went away"); return 1 } Ok(Some(m)) => m, Ok(None) => continue };
        match m.kind {
            dbus::CALL => st.handle(&mut bus, &m),
            dbus::RETURN | dbus::ERROR => if let Some(i) = st.asked.iter().position(|q| q.serial == m.reply_to && q.agent == m.sender) { st.done(&mut bus, i, m.kind == dbus::ERROR); },
            _ if m.member == "NameOwnerChanged" => {
                let a = m.args();
                let (Some(who), Some("")) = (a.first().and_then(|x| x.str()), a.get(2).and_then(|x| x.str())) else { continue };
                st.agents.retain(|g| g.sender != who);
                st.asked.retain(|q| q.msg.sender != who);
                while let Some(i) = st.asked.iter().position(|q| q.agent == who) { st.done(&mut bus, i, true); }
            }
            _ => {}
        }
    }
}
