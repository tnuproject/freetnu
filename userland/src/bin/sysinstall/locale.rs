//! Languages and keyboards: the console uses FreeBSD's vt keymaps, graphical
//! sessions use XKB layouts.
use tnu::prelude::*;

/// Console keymap, XKB layout, XKB variant. A keymap that is not listed uses
/// the part of its name before the first dot.
const XKB: &[(&str, &str, &str)] = &[
    ("am", "am", ""), ("be", "be", "nodeadkeys"), ("be.acc", "be", ""), ("bg.bds", "bg", ""), ("bg.phonetic", "bg", "phonetic"),
    ("br", "br", ""), ("br.noacc", "br", "nodeadkeys"), ("br.lenovo", "br", "thinkpad"), ("by", "by", ""),
    ("centraleuropean", "cz", ""), ("centraleuropean.qwerty", "cz", "qwerty"), ("colemak-dh.acc", "us", "colemak_dh"), ("colemak.acc", "us", "colemak"),
    ("cz", "cz", "qwerty"), ("cz.qwertz", "cz", ""), ("dk", "dk", "nodeadkeys"), ("dk.acc", "dk", ""), ("dk.macbook", "dk", "mac"),
    ("nl", "nl", ""), ("nordic.asus-eee", "se", ""), ("ee", "ee", ""), ("fi", "fi", ""),
    ("fr", "fr", "nodeadkeys"), ("fr.acc", "fr", ""), ("fr.bepo", "fr", "bepo"), ("fr.macbook", "fr", "mac"), ("fr.dvorak", "fr", "dvorak"), ("fr.dvorak.acc", "fr", "dvorak"),
    ("ca", "ca", ""), ("ca-fr", "ca", ""), ("ca-multi", "ca", "multix"),
    ("de", "de", ""), ("de.acc", "de", ""), ("de.noacc", "de", "nodeadkeys"), ("gr", "gr", ""), ("gr.elot.acc", "gr", ""), ("gr.101.acc", "gr", ""),
    ("il", "il", ""), ("hr", "hr", ""), ("hu.101", "hu", ""), ("hu.102", "hu", ""), ("is", "is", ""), ("is.acc", "is", ""), ("it", "it", ""),
    ("jp", "jp", ""), ("jp.capsctrl", "jp", ""), ("kz.kst", "kz", ""), ("kz.io", "kz", ""),
    ("latinamerican", "latam", "nodeadkeys"), ("latinamerican.acc", "latam", ""), ("lt", "lt", ""), ("no", "no", ""), ("no.dvorak", "no", "dvorak"),
    ("pl", "pl", ""), ("pl.dvorak", "pl", "dvorak"), ("pt", "pt", "nodeadkeys"), ("pt.acc", "pt", ""),
    ("ru", "ru", "legacy"), ("ru.shift", "ru", ""), ("ru.win", "ru", ""), ("es", "es", ""), ("es.acc", "es", ""), ("es.dvorak", "es", "dvorak"),
    ("si", "si", ""), ("sk", "sk", "qwerty"), ("sk.qwertz", "sk", ""), ("se", "se", ""),
    ("ch", "ch", "de_nodeadkeys"), ("ch.acc", "ch", ""), ("ch.macbook.acc", "ch", "de_mac"), ("ch-fr", "ch", "fr_nodeadkeys"), ("ch-fr.acc", "ch", "fr"),
    ("tr", "tr", ""), ("tr.f", "tr", "f"), ("uk", "gb", ""), ("uk.capsctrl", "gb", ""), ("uk.dvorak", "gb", "dvorak"), ("uk.macbook", "gb", "mac"),
    ("us", "us", ""), ("us.acc", "us", "altgr-intl"), ("us.intl.acc", "us", "intl"), ("us.dvorak", "us", "dvorak"), ("us.dvorakr", "us", "dvorak-r"), ("us.dvorakl", "us", "dvorak-l"),
    ("us.dvorakp", "us", "dvp"), ("us.dvorakx", "us", "dvorak"), ("us.macbook", "us", "mac"), ("ua", "ua", ""), ("ua.shift.alt", "ua", ""),
];

pub fn xkb_of(keymap: &str) -> (&str, &str) {
    match XKB.iter().find(|(k, ..)| *k == keymap) { Some((_, l, v)) => (l, v), None => (keymap.split('.').next().unwrap_or("us"), "") }
}

pub fn check_xkb(layout: &str, variant: &str, options: &str) -> Result<(), String> {
    let word = |s: &str, more: &[u8]| s.len() <= 64 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || more.contains(&c));
    if layout.is_empty() || !layout.split(',').all(|l| !l.is_empty() && word(l, b"")) { return Err(format!("xkb_layout={}: expected names such as it or us,ru", layout)); }
    if !variant.split(',').all(|v| word(v, b"")) || variant.split(',').count() > layout.split(',').count() { return Err(format!("xkb_variant={}: expected one name (or nothing) for each layout of '{}'", variant, layout)); }
    if !options.split(',').all(|o| word(o, b":+")) { return Err(format!("xkb_options={}: expected names such as grp:alt_shift_toggle", options)); }
    // the list of layouts comes with the desktop: only there can names be looked up
    let rules = tnu::fs::read_to_string("/usr/share/X11/xkb/rules/base.lst").or_else(|_| tnu::fs::read_to_string("/usr/share/X11/xkb/rules/evdev.lst")).unwrap_or_default();
    let (mut part, mut known, mut variants) = ("", Vec::new(), Vec::new());
    for l in rules.lines() {
        if let Some(p) = l.strip_prefix("! ") { part = p.trim(); continue; }
        let mut w = l.split_whitespace();
        match (part, w.next(), w.next()) { ("layout", Some(n), _) => known.push(n), ("variant", Some(v), Some(l)) => variants.push((v, l.trim_end_matches(':'))), _ => {} }
    }
    if known.is_empty() { return Ok(()); }
    let vs: Vec<&str> = variant.split(',').collect();
    for (i, l) in layout.split(',').enumerate() {
        if !known.contains(&l) { return Err(format!("unknown keyboard layout '{}'", l)); }
        let v = vs.get(i).copied().unwrap_or("");
        if !v.is_empty() && !variants.contains(&(v, l)) { return Err(format!("the keyboard layout '{}' has no variant '{}'", l, v)); }
    }
    Ok(())
}

/// Offered by the text UI: locale, name of the language, usual keymap, usual time zone.
pub const LANGS: &[(&str, &str, &str, &str)] = &[
    ("en_US.UTF-8", "English (United States)", "us", "America/New_York"), ("en_GB.UTF-8", "English (United Kingdom)", "uk", "Europe/London"),
    ("en_AU.UTF-8", "English (Australia)", "us", "Australia/Sydney"), ("en_CA.UTF-8", "English (Canada)", "us", "America/Toronto"), ("en_IN.UTF-8", "English (India)", "us", "Asia/Kolkata"),
    ("ar_EG.UTF-8", "Arabic (Egypt)", "us", "Africa/Cairo"), ("be_BY.UTF-8", "Belarusian", "by", "Europe/Minsk"), ("bg_BG.UTF-8", "Bulgarian", "bg.bds", "Europe/Sofia"),
    ("bs_BA.UTF-8", "Bosnian", "hr", "Europe/Sarajevo"), ("ca_ES.UTF-8", "Catalan", "es", "Europe/Madrid"), ("cs_CZ.UTF-8", "Czech", "cz.qwertz", "Europe/Prague"),
    ("da_DK.UTF-8", "Danish", "dk", "Europe/Copenhagen"), ("de_AT.UTF-8", "German (Austria)", "de", "Europe/Vienna"), ("de_CH.UTF-8", "German (Switzerland)", "ch.acc", "Europe/Zurich"),
    ("de_DE.UTF-8", "German (Germany)", "de", "Europe/Berlin"), ("el_GR.UTF-8", "Greek", "gr", "Europe/Athens"), ("es_AR.UTF-8", "Spanish (Argentina)", "latinamerican", "America/Argentina/Buenos_Aires"),
    ("es_ES.UTF-8", "Spanish (Spain)", "es", "Europe/Madrid"), ("es_MX.UTF-8", "Spanish (Mexico)", "latinamerican", "America/Mexico_City"), ("et_EE.UTF-8", "Estonian", "ee", "Europe/Tallinn"),
    ("fi_FI.UTF-8", "Finnish", "fi", "Europe/Helsinki"), ("fr_BE.UTF-8", "French (Belgium)", "be.acc", "Europe/Brussels"), ("fr_CA.UTF-8", "French (Canada)", "ca-fr", "America/Montreal"),
    ("fr_CH.UTF-8", "French (Switzerland)", "ch-fr.acc", "Europe/Zurich"), ("fr_FR.UTF-8", "French (France)", "fr", "Europe/Paris"), ("he_IL.UTF-8", "Hebrew", "il", "Asia/Jerusalem"),
    ("hr_HR.UTF-8", "Croatian", "hr", "Europe/Zagreb"), ("hu_HU.UTF-8", "Hungarian", "hu.102", "Europe/Budapest"), ("id_ID.UTF-8", "Indonesian", "us", "Asia/Jakarta"),
    ("is_IS.UTF-8", "Icelandic", "is", "Atlantic/Reykjavik"), ("it_CH.UTF-8", "Italian (Switzerland)", "ch.acc", "Europe/Zurich"), ("it_IT.UTF-8", "Italian (Italy)", "it", "Europe/Rome"),
    ("ja_JP.UTF-8", "Japanese", "jp", "Asia/Tokyo"), ("kk_KZ.UTF-8", "Kazakh", "kz.kst", "Asia/Almaty"), ("ko_KR.UTF-8", "Korean", "us", "Asia/Seoul"), ("lt_LT.UTF-8", "Lithuanian", "lt", "Europe/Vilnius"),
    ("nb_NO.UTF-8", "Norwegian", "no", "Europe/Oslo"), ("nl_BE.UTF-8", "Dutch (Belgium)", "be.acc", "Europe/Brussels"), ("nl_NL.UTF-8", "Dutch (Netherlands)", "us", "Europe/Amsterdam"),
    ("pl_PL.UTF-8", "Polish", "pl", "Europe/Warsaw"), ("pt_BR.UTF-8", "Portuguese (Brazil)", "br", "America/Sao_Paulo"), ("pt_PT.UTF-8", "Portuguese (Portugal)", "pt.acc", "Europe/Lisbon"),
    ("ro_RO.UTF-8", "Romanian", "us", "Europe/Bucharest"), ("ru_RU.UTF-8", "Russian", "ru.win", "Europe/Moscow"), ("sk_SK.UTF-8", "Slovak", "sk.qwertz", "Europe/Bratislava"),
    ("sl_SI.UTF-8", "Slovenian", "si", "Europe/Ljubljana"), ("sr_RS.UTF-8", "Serbian", "hr", "Europe/Belgrade"), ("sv_SE.UTF-8", "Swedish", "se", "Europe/Stockholm"),
    ("tr_TR.UTF-8", "Turkish", "tr", "Europe/Istanbul"), ("uk_UA.UTF-8", "Ukrainian", "ua", "Europe/Kyiv"), ("vi_VN.UTF-8", "Vietnamese", "us", "Asia/Ho_Chi_Minh"),
    ("zh_CN.UTF-8", "Chinese (China)", "us", "Asia/Shanghai"), ("zh_TW.UTF-8", "Chinese (Taiwan)", "us", "Asia/Taipei"),
];
