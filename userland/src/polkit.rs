//! The actions that programs ask PolicyKit about: /usr/share/polkit-1/actions,
//! XML files that say who may do each of them.
use crate::prelude::*;
use crate::fs;

pub const DIR: &str = "/usr/share/polkit-1/actions";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rule { No, Yes, Own, OwnKeep, Admin, AdminKeep }

#[derive(Clone, Debug)]
pub struct Action {
    pub id: String, pub description: String, pub message: String, pub vendor: String, pub url: String, pub icon: String,
    /// for anybody, for the users of a session that is not in front, for those of the one in front
    pub any: Rule, pub inactive: Rule, pub active: Rule,
    pub notes: Vec<(String, String)>,
}

fn rule(s: &str) -> Rule {
    match s.trim() { "yes" => Rule::Yes, "auth_self" => Rule::Own, "auth_self_keep" => Rule::OwnKeep, "auth_admin" => Rule::Admin, "auth_admin_keep" => Rule::AdminKeep, _ => Rule::No }
}

impl Rule {
    pub fn code(self) -> u32 { match self { Rule::No => 0, Rule::Own => 1, Rule::Admin => 2, Rule::OwnKeep => 3, Rule::AdminKeep => 4, Rule::Yes => 5 } }
}

fn unescape(s: &str) -> String {
    s.trim().replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Contents of the first element `name` without attributes (xml:lang ones are
/// translations).
fn plain(t: &str, name: &str) -> Option<String> {
    let open = format!("<{}>", name);
    let i = t.find(&open)? + open.len();
    let j = t[i..].find("</")?;
    Some(unescape(&t[i..i + j]))
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let i = tag.find(&format!("{}=", name))? + name.len() + 1;
    let q = tag[i..].chars().next().filter(|c| *c == '"' || *c == '\'')?;
    tag[i + 1..].split(q).next()
}

pub fn parse(t: &str) -> Vec<Action> {
    // comments may hold anything
    let mut text = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("<!--") { text.push_str(&rest[..i]); rest = rest[i..].find("-->").map_or("", |j| &rest[i + j + 3..]); }
    text.push_str(rest);
    let head = text.split("<action").next().unwrap_or("");
    let (vendor, url, icon) = (plain(head, "vendor"), plain(head, "vendor_url"), plain(head, "icon_name"));
    let mut out = Vec::new();
    for a in text.split("<action").skip(1) {
        let a = a.split("</action>").next().unwrap_or("");
        let Some((tag, body)) = a.split_once('>') else { continue };
        let Some(id) = attribute(tag, "id") else { continue };
        let own = |n: &str, d: &Option<String>| plain(body, n).or_else(|| d.clone()).unwrap_or_default();
        let level = |n: &str| plain(body, n).map_or(Rule::No, |v| rule(&v));
        let notes = body.split("<annotate").skip(1).filter_map(|x| { let (tag, r) = x.split_once('>')?; Some((attribute(tag, "key")?.to_string(), unescape(r.split("</").next()?))) }).collect();
        out.push(Action { id: id.to_string(), description: own("description", &None), message: own("message", &None), vendor: own("vendor", &vendor), url: own("vendor_url", &url), icon: own("icon_name", &icon),
            any: level("allow_any"), inactive: level("allow_inactive"), active: level("allow_active"), notes });
    }
    out
}

pub fn all() -> Vec<Action> {
    let mut names: Vec<String> = fs::read_dir(DIR).unwrap_or_default().into_iter().map(|e| e.name).filter(|n| n.ends_with(".policy")).collect();
    names.sort();
    names.iter().flat_map(|n| parse(&fs::read_to_string(&format!("{}/{}", DIR, n)).unwrap_or_default())).collect()
}

/// The action pkexec asks for when it runs `prog`, if a package has one.
pub fn for_program(prog: &str) -> Option<String> {
    all().into_iter().find(|a| a.notes.iter().any(|(k, v)| k == "org.freedesktop.policykit.exec.path" && v == prog)).map(|a| a.id)
}
