//! The D-Bus interface of BlueZ (doc/org.bluez.*.rst there), as far as
//! Plasma's Bluetooth pages and PipeWire use it.
use crate::audio::{self, Endpoint};
use crate::dev::{self, uuid16, Addr, Dev};
use crate::{Ask, Bt, Reply};
use tnu::dbus::{self, as_, asv, o, s, Bus, Msg, Val};
use tnu::prelude::*;
use alloc::collections::BTreeMap;
use tnu::fs;

const HCI: &str = "/org/bluez/hci0";
const PROPS: &str = "org.freedesktop.DBus.Properties"; const OM: &str = "org.freedesktop.DBus.ObjectManager";
const ADAPTER: &str = "org.bluez.Adapter1"; const DEVICE: &str = "org.bluez.Device1"; const MEDIA: &str = "org.bluez.Media1"; const TRANSPORT: &str = "org.bluez.MediaTransport1";

pub type Props = Vec<(&'static str, Val)>;
pub type Objects = BTreeMap<String, Vec<(&'static str, Props)>>;

pub fn path(a: &Addr) -> String { format!("{}/dev_{}", HCI, dev::show(a).replace(':', "_")) }
fn addr_of(p: &str) -> Option<Addr> { dev::parse(p.strip_prefix(HCI)?.strip_prefix("/dev_")?.split('/').next()?) }

fn device(d: &Dev) -> Vec<(&'static str, Props)> {
    let u: Vec<&str> = d.uuids.iter().map(|x| x.as_str()).collect();
    let mut p = vec![("Address", s(&dev::show(&d.addr))), ("AddressType", s(if d.kind == dev::RANDOM { "random" } else { "public" })), ("Alias", s(&d.alias())), ("Icon", s(d.icon())),
        ("Paired", Val::B(d.bonded)), ("Bonded", Val::B(d.bonded)), ("Trusted", Val::B(d.trusted)), ("Blocked", Val::B(d.blocked)), ("LegacyPairing", Val::B(false)), ("Connected", Val::B(d.conn.is_some())),
        ("ServicesResolved", Val::B(d.conn.is_some() && d.resolved)), ("UUIDs", as_(&u)), ("Adapter", o(HCI))];
    if !d.name.is_empty() { p.push(("Name", s(&d.name))); }
    if d.class != 0 { p.push(("Class", Val::U(d.class))); }
    if d.appearance != 0 { p.push(("Appearance", Val::Q(d.appearance))); }
    if let Some(r) = d.rssi.filter(|_| d.conn.is_none()) { p.push(("RSSI", Val::N(r))); }
    let mut v = vec![(DEVICE, p)];
    if d.input() { v.push(("org.bluez.Input1", vec![("ReconnectMode", s("any"))])); }
    if let Some(b) = d.battery.filter(|_| d.conn.is_some()) { v.push(("org.bluez.Battery1", vec![("Percentage", Val::Y(b)), ("Source", s("GATT"))])); }
    v
}

impl Bt {
    pub fn bus_connect(&mut self) {
        self.bus_try = crate::hci::now() + 3000;
        if self.bus.is_some() || !fs::exists(dbus::SYSTEM_BUS) { return; }
        let Ok(mut b) = Bus::connect(dbus::SYSTEM_BUS) else { return };
        if !b.own("org.bluez") { return eprintln!("tnu-btd: another program is org.bluez"); }
        b.add_match("type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged'");
        self.bus = Some(b);
        self.cache = Objects::new();
        self.dirty = true;
    }
    pub fn dbus_error(&mut self, m: &Msg, n: &str, t: &str) { if let Some(b) = self.bus.as_mut() { b.error(m, n, t); } }
    fn ok(&mut self, m: &Msg, v: &[Val]) { if let Some(b) = self.bus.as_mut() { b.reply(m, v); } }

    fn objects(&self) -> Objects {
        let mut m = Objects::new();
        m.insert(String::from("/org/bluez"), vec![("org.bluez.AgentManager1", vec![]), ("org.bluez.ProfileManager1", vec![])]);
        let a = uuid16(0x110A);
        m.insert(String::from(HCI), vec![(ADAPTER, vec![("Address", s(&dev::show(&self.hci.addr))), ("AddressType", s("public")), ("Name", s(&self.name)), ("Alias", s(&self.name)), ("Class", Val::U(0x1C010C)),
            ("Powered", Val::B(self.on)), ("PowerState", s(if self.on { "on" } else { "off" })), ("Discoverable", Val::B(self.visible)), ("DiscoverableTimeout", Val::U(180)), ("Pairable", Val::B(true)), ("PairableTimeout", Val::U(0)),
            ("Discovering", Val::B(self.scanning)), ("UUIDs", as_(&[a.as_str()])), ("Modalias", s("usb:v1D6Bp0246d0550")), ("Roles", as_(&["central"]))]), (MEDIA, vec![("SupportedUUIDs", as_(&[a.as_str()]))])]);
        for d in &self.devs { m.insert(path(&d.addr), device(d)); }
        for x in self.streams.iter().filter(|x| x.now as u8 >= audio::Now::Setting as u8) { m.insert(x.path.clone(), vec![(TRANSPORT, audio::props(x))]); }
        m
    }
    /// Say what has changed.
    pub fn publish(&mut self) {
        if self.bus.is_none() { return; }
        let new = self.objects();
        let old = core::mem::replace(&mut self.cache, new.clone());
        let b = self.bus.as_mut().unwrap();
        for (p, l) in &old {
            let gone: Vec<&str> = l.iter().filter(|i| !new.get(p).is_some_and(|n| n.iter().any(|x| x.0 == i.0))).map(|i| i.0).collect();
            if !gone.is_empty() { b.signal("/", OM, "InterfacesRemoved", &[o(p), as_(&gone)]); }
        }
        for (p, l) in new {
            let was = old.get(&p);
            let added: Vec<(&str, Vec<(&str, Val)>)> = l.iter().filter(|i| !was.is_some_and(|w| w.iter().any(|x| x.0 == i.0))).cloned().collect();
            if !added.is_empty() { b.signal("/", OM, "InterfacesAdded", &[o(&p), dbus::asasv(added)]); }
            for (i, props) in l {
                let Some(w) = was.and_then(|w| w.iter().find(|x| x.0 == i)) else { continue };
                b.props_changed(&p, i, props.into_iter().filter(|x| !w.1.contains(x)).collect());
            }
        }
    }

    // -------------------------------------------------------------- the agent

    /// Who answers for the pairing with `a`: the program that asked for it, if
    /// it has an agent, else the one for everything.
    fn agent_for(&self, a: &Addr) -> Option<(String, String)> {
        self.agents.iter().find(|x| self.pair_by.as_ref().is_some_and(|p| p.0 == *a && p.1 == x.0)).or(self.agent.as_ref()).cloned()
    }
    pub fn dbus_ask(&mut self, a: &Addr, q: Ask) -> bool {
        let (Some((who, at)), Some(b)) = (self.agent_for(a), self.bus.as_mut()) else { return false };
        let p = o(&path(a));
        let (f, args) = match q {
            Ask::Confirm(n) => ("RequestConfirmation", vec![p, Val::U(n)]), Ask::Allow => ("RequestAuthorization", vec![p]), Ask::Show(n) => ("DisplayPasskey", vec![p, Val::U(n), Val::Q(0)]),
            Ask::Passkey => ("RequestPasskey", vec![p]), Ask::Pin => ("RequestPinCode", vec![p]), Ask::ShowPin(n) => ("DisplayPinCode", vec![p, s(&format!("{:06}", n))]),
        };
        let n = b.call(&who, &at, "org.bluez.Agent1", f, &args);
        self.asked.push((n, *a, q));
        true
    }
    /// The pairing is over: a question still open means nothing now.
    pub fn withdraw(&mut self, a: &Addr) {
        let n = self.asked.len();
        self.asked.retain(|x| x.1 != *a);
        if self.asked.len() != n { if let (Some((who, at)), Some(b)) = (self.agent_for(a), self.bus.as_mut()) { b.call(&who, &at, "org.bluez.Agent1", "Cancel", &[]); } }
    }
    fn agent_said(&mut self, m: &Msg) {
        let i = self.asked.iter().position(|x| x.0 == m.reply_to).unwrap();
        let (_, a, q) = self.asked.remove(i);
        let v = m.args().first().cloned();
        let ok = m.kind == dbus::RETURN;
        match q {
            Ask::Pin => { let t = v.as_ref().and_then(|x| x.str()).map(String::from).filter(|_| ok); self.pin(&a, t.as_deref()); }
            Ask::Passkey => { let n = v.as_ref().and_then(|x| x.u32()).filter(|_| ok); self.told(&a, q, n); }
            Ask::Show(_) | Ask::ShowPin(_) => {}
            _ => self.told(&a, q, ok.then_some(0)),
        }
    }
    /// A program has left the bus: with it go its agent, its codecs, its search.
    fn left(&mut self, who: &str) {
        self.agents.retain(|x| x.0 != who);
        if self.agent.as_ref().is_some_and(|x| x.0 == who) { self.agent = self.agents.last().cloned(); }
        self.endpoints.retain(|e| e.owner != who);
        let v: Vec<u16> = self.streams.iter().filter(|x| x.ep.as_ref().is_some_and(|e| e.0 == who)).map(|x| x.h).collect();
        for h in v { self.audio_close(h); }
        self.scan_owners.retain(|x| x != who);
        if self.scan_owners.is_empty() && self.scanning && self.scan_bus { self.scan_bus = false; self.discover(false); }
    }

    // -------------------------------------------------------------- calls

    pub fn dbus(&mut self, m: Msg) {
        if m.kind == dbus::RETURN || m.kind == dbus::ERROR {
            if self.asked.iter().any(|x| x.0 == m.reply_to) { return self.agent_said(&m); }
            if let Some(i) = self.apps.iter().position(|x| x.0 == m.reply_to) { let (_, call) = self.apps.remove(i); return self.app_told(call, &m); }
            self.audio_reply(&m);
            return;
        }
        let a = m.args();
        let arg = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
        if m.kind == dbus::SIGNAL { if m.member == "NameOwnerChanged" && arg(2).is_empty() { self.left(&arg(0)); } return; }
        let at = addr_of(&m.path);
        match (m.iface.as_str(), m.member.as_str()) {
            ("org.freedesktop.DBus.Peer", "Ping") => self.ok(&m, &[]),
            (_, "Introspect") => { let x = self.introspect(&m.path); self.ok(&m, &[s(&x)]) }
            (_, "GetManagedObjects") => { let v = self.objects().into_iter().map(|(p, l)| Val::E(Box::new(o(&p)), Box::new(dbus::asasv(l)))).collect(); self.ok(&m, &[Val::A("{oa{sa{sv}}}".into(), v)]) }
            (PROPS, "GetAll" | "Get") => {
                let p = self.objects().remove(&m.path).and_then(|l| l.into_iter().find(|i| i.0 == arg(0))).map(|i| i.1);
                match (m.member.as_str(), p) {
                    ("GetAll", Some(p)) => self.ok(&m, &[asv(p)]),
                    (_, Some(p)) => match p.into_iter().find(|x| x.0 == arg(1)) { Some((_, v)) => self.ok(&m, &[dbus::v(v)]), None => self.dbus_error(&m, "org.freedesktop.DBus.Error.InvalidArgs", "no such property") },
                    _ => self.dbus_error(&m, "org.freedesktop.DBus.Error.UnknownObject", "no such object or interface"),
                }
            }
            (PROPS, "Set") => {
                let (n, v) = (arg(1), a.get(2));
                let on = v.and_then(|x| x.bool()).unwrap_or(false);
                match (arg(0).as_str(), n.as_str(), at) {
                    (ADAPTER, "Powered", _) => self.power(on),
                    (ADAPTER, "Discoverable", _) => { self.visible = on; self.visible_until = crate::hci::now() + 180_000; self.scan_mode(); }
                    (ADAPTER, "Alias" | "Pairable" | "PairableTimeout" | "DiscoverableTimeout", _) => {}
                    (DEVICE, "Trusted", Some(a)) => { if let Some(d) = self.dev(&a) { d.trusted = on; } self.changed(); }
                    (DEVICE, "Blocked", Some(a)) => { let h = self.dev(&a).and_then(|d| { d.blocked = on; d.conn }); if let Some(h) = h.filter(|_| on) { self.drop_link(h); } self.changed(); }
                    (DEVICE, "Alias", Some(a)) => { if let (Some(d), Some(t)) = (self.dev(&a), v.and_then(|x| x.str())) { d.name = t.to_string(); } self.changed(); }
                    (TRANSPORT, _, _) | (DEVICE, "WakeAllowed", _) => {}
                    _ => return self.dbus_error(&m, "org.freedesktop.DBus.Error.PropertyReadOnly", "this cannot be changed"),
                }
                self.dirty = true;
                self.ok(&m, &[]);
            }
            ("org.bluez.AgentManager1", "RegisterAgent") => { self.agents.retain(|x| x.0 != m.sender); let x = (m.sender.clone(), arg(0)); self.agents.push(x.clone()); if self.agent.is_none() { self.agent = Some(x); } self.ok(&m, &[]) }
            ("org.bluez.AgentManager1", "RequestDefaultAgent") => { if let Some(x) = self.agents.iter().find(|x| x.0 == m.sender) { self.agent = Some(x.clone()); } self.ok(&m, &[]) }
            ("org.bluez.AgentManager1", "UnregisterAgent") => { self.agents.retain(|x| x.0 != m.sender); if self.agent.as_ref().is_some_and(|x| x.0 == m.sender) { self.agent = self.agents.last().cloned(); } self.ok(&m, &[]) }
            ("org.bluez.ProfileManager1", _) => self.ok(&m, &[]),
            (ADAPTER, "StartDiscovery") => {
                if !self.on { return self.dbus_error(&m, "org.bluez.Error.NotReady", "Bluetooth is off"); }
                if !self.scan_owners.contains(&m.sender) { self.scan_owners.push(m.sender.clone()); }
                self.scan_bus = true;
                self.discover(true);
                self.ok(&m, &[])
            }
            (ADAPTER, "StopDiscovery") => { self.scan_owners.retain(|x| *x != m.sender); if self.scan_owners.is_empty() { self.scan_bus = false; self.discover(false); } self.ok(&m, &[]) }
            (ADAPTER, "SetDiscoveryFilter") => self.ok(&m, &[]),
            (ADAPTER, "GetDiscoveryFilters") => self.ok(&m, &[as_(&["Transport"])]),
            (ADAPTER, "RemoveDevice") => match addr_of(&arg(0)).filter(|a| self.devs.iter().any(|d| d.addr == *a)) { Some(a) => { self.forget(&a); self.ok(&m, &[]) } None => self.dbus_error(&m, "org.bluez.Error.DoesNotExist", "no such device") },
            (DEVICE, "Connect" | "ConnectProfile" | "Pair") if at.is_some() => { let pair = m.member == "Pair"; if pair { self.pair_by = Some((at.unwrap(), m.sender.clone())); } self.connect(&at.unwrap(), pair, Reply::Bus(m)) }
            (DEVICE, "Disconnect" | "DisconnectProfile" | "CancelPairing") if at.is_some() => match self.dev(&at.unwrap()).and_then(|d| d.conn) {
                Some(h) => { self.drop_link(h); self.ok(&m, &[]) } None => self.dbus_error(&m, "org.bluez.Error.NotConnected", "not connected") },
            (MEDIA, "RegisterEndpoint") => { let e = endpoint(&m.sender, &arg(0), &|k| a.get(1).and_then(|x| x.get(k)).cloned()); self.endpoints.extend(e); self.ok(&m, &[]) }
            (MEDIA, "UnregisterEndpoint") => { self.endpoints.retain(|e| e.owner != m.sender || e.path != arg(0)); self.ok(&m, &[]) }
            (MEDIA, "RegisterApplication") => { if let Some(b) = self.bus.as_mut() { let n = b.call(&m.sender, &arg(0), OM, "GetManagedObjects", &[]); self.apps.push((n, m)); } }
            (MEDIA, "UnregisterApplication") => { self.endpoints.retain(|e| e.owner != m.sender); self.ok(&m, &[]) }
            (MEDIA, "RegisterPlayer" | "UnregisterPlayer") => self.ok(&m, &[]),
            (TRANSPORT, "Acquire") => self.audio_acquire(m, true),
            (TRANSPORT, "TryAcquire") => self.audio_acquire(m, false),
            (TRANSPORT, "Release") => { if let Some(h) = self.streams.iter().find(|x| x.path == m.path).map(|x| x.h) { self.audio_release(h); } self.ok(&m, &[]) }
            _ => self.dbus_error(&m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{} here", m.iface, m.member)),
        }
    }
    /// The codecs a sound server has, one object each
    fn app_told(&mut self, call: Msg, m: &Msg) {
        if m.kind != dbus::RETURN { return self.dbus_error(&call, "org.bluez.Error.Failed", "no objects"); }
        self.endpoints.retain(|e| e.owner != call.sender);
        for e in m.args().first().map(|x| x.items().to_vec()).unwrap_or_default() {
            let Val::E(p, ifs) = &e else { continue };
            let Some(props) = ifs.get("org.bluez.MediaEndpoint1") else { continue };
            self.endpoints.extend(endpoint(&call.sender, p.str().unwrap_or(""), &|k| props.get(k).cloned()));
        }
        tnu::sys::klog(&format!("tnu-btd: the sound server offers {} audio codecs", self.endpoints.len()));
        self.ok(&call, &[]);
    }
    fn introspect(&self, at: &str) -> String {
        let all = self.objects();
        let mut x = String::from("<node>\n");
        if let Some(l) = all.get(at) { for (i, p) in l { x.push_str(&format!(" <interface name=\"{}\">\n", i)); for (n, v) in p { x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"read\"/>\n", n, v.sig())); } x.push_str(" </interface>\n"); } }
        let pre = if at == "/" { String::from("/") } else { format!("{}/", at) };
        let mut kids: Vec<&str> = all.keys().filter_map(|k| k.strip_prefix(&pre)).map(|r| r.split('/').next().unwrap_or("")).collect();
        kids.dedup();
        for k in kids { x.push_str(&format!(" <node name=\"{}\"/>\n", k)); }
        x + "</node>\n"
    }
}

fn endpoint(owner: &str, path: &str, get: &dyn Fn(&str) -> Option<Val>) -> Option<Endpoint> {
    Some(Endpoint { owner: owner.to_string(), path: path.to_string(), uuid: get("UUID")?.str()?.to_string(), codec: get("Codec")?.u32()? as u8, caps: get("Capabilities")?.bytes()? })
}
