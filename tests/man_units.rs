//! Unit tests of the manual page formatter of man(1) (userland/src/roff.rs),
//! run on the build host:
//!
//!     rustc --edition 2021 -A dead_code --test tests/man_units.rs -o build/man_units && build/man_units
//!
//! (`make check-man` runs them after tools/check_man.py.) The pages in
//! tests/man are compared with what the formatter made of them when its
//! output was last read by a person: after a deliberate change regenerate
//! them with `build/manhost render FILE > FILE.txt` and read the diff.
extern crate alloc;

#[path = "../userland/src/roff.rs"]
mod roff;
use roff::{name_line, render, so_target, Options};

const PLAIN: Options = Options { width: 78, ansi: false, os: "FreeTNU 0.6.2" };

fn text(src: &str) -> String { render(src, &PLAIN).text }
/// The body of a page without header, footer and blank lines.
fn body(src: &str) -> Vec<String> {
    let t = text(src);
    let l: Vec<&str> = t.lines().collect();
    l[1..l.len() - 1].iter().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect()
}
fn mdoc(b: &str) -> String { format!(".Dd December 22, 2026\n.Dt T 1\n.Os\n.Sh NAME\n.Nm t\n.Nd test\n.Sh DESCRIPTION\n{}\n", b) }
fn man(b: &str) -> String { format!(".TH T 1 2026-12-22 src manual\n.SH DESCRIPTION\n{}\n", b) }
fn last(src: &str) -> String { body(src).last().unwrap().trim().to_string() }

#[test]
fn golden_pages() {
    for (page, want) in [
        (include_str!("man/pkgdemo.1"), include_str!("man/pkgdemo.1.txt")),
        (include_str!("man/svcdemo.8"), include_str!("man/svcdemo.8.txt")),
        (include_str!("man/bsddemo.8"), include_str!("man/bsddemo.8.txt")),
    ] {
        let p = render(page, &Options { width: 78, ansi: false, os: "FreeTNU" });
        assert!(p.problems.is_empty(), "{:?}", p.problems);
        if p.text != want {
            for (a, b) in p.text.lines().zip(want.lines()) { assert_eq!(a, b); }
            assert_eq!(p.text.lines().count(), want.lines().count());
        }
    }
}

#[test]
fn header_and_footer() {
    let t = text(&mdoc("x"));
    let l: Vec<&str> = t.lines().collect();
    assert_eq!(l[0], "T(1)                   FreeTNU General Commands Manual                    T(1)");
    assert_eq!(*l.last().unwrap(), "FreeTNU 0.6.2                 December 22, 2026                  FreeTNU 0.6.2");
    let t = text(&man("x"));
    let l: Vec<&str> = t.lines().collect();
    assert!(l[0].starts_with("T(1)") && l[0].ends_with("T(1)") && l[0].contains("manual"));
    assert!(l.last().unwrap().starts_with("src") && l.last().unwrap().ends_with("T(1)"));
    assert!(l.iter().all(|l| l.chars().count() <= 78));
}

#[test]
fn plain_output_has_no_escape_sequences() {
    for page in [include_str!("man/pkgdemo.1"), include_str!("man/bsddemo.8")] {
        assert!(!text(page).contains('\x1b'));
        assert!(text(page).bytes().all(|b| b == b'\n' || b >= 0x20));
    }
}

#[test]
fn ansi_output_is_bold_and_underline_and_resets_on_every_line() {
    let p = render(&mdoc(".Nm\n.Fl a\n.Ar file\n.Pa /etc/motd ."), &Options { width: 78, ansi: true, os: "" });
    assert!(p.text.contains("\x1b[1mt\x1b[0m \x1b[1m-a\x1b[0m \x1b[4mfile\x1b[0m \x1b[4m/etc/motd\x1b[0m."), "{:?}", p.text);
    for l in p.text.lines() {
        let on = l.matches("\x1b[1m").count() + l.matches("\x1b[4m").count() + l.matches("\x1b[1;4m").count();
        assert_eq!(on, l.matches("\x1b[0m").count(), "{:?}", l);
        assert!(!l.ends_with(' '));
    }
    // a section heading is bold
    assert!(p.text.contains("\x1b[1mDESCRIPTION\x1b[0m\n"));
}

#[test]
fn width_is_kept() {
    // (below about 60 columns deeply nested lists keep 20 columns of text and may go over)
    for w in [60, 78, 100, 132] {
        let p = render(include_str!("man/bsddemo.8"), &Options { width: w, ansi: false, os: "FreeTNU" });
        for l in p.text.lines() { assert!(l.chars().count() <= w, "width {}: {:?}", w, l); }
    }
}

#[test]
fn unknown_macros_are_reported_and_print_nothing() {
    let p = render(&mdoc("before\n.Zz arg\nafter\n.Bogus"), &PLAIN);
    assert_eq!(p.problems, vec![(9, "unknown macro .Zz".to_string()), (11, "unknown macro .Bogus".to_string())]);
    assert_eq!(last(&mdoc("before\n.Zz arg\nafter")), "before after");
    let p = render(&man("a\n.XYZ q\nb"), &PLAIN);
    assert_eq!(p.problems, vec![(4, "unknown macro .XYZ".to_string())]);
    assert_eq!(last(&man("a\n.XYZ q\nb")), "a b");
}

#[test]
fn structural_mistakes_are_reported() {
    let msgs = |src: &str| -> Vec<String> { render(src, &PLAIN).problems.into_iter().map(|p| p.1).collect() };
    assert_eq!(msgs(&mdoc(".Bl -tag -width Ds\n.It a\nb")), vec![".Bl without .El"]);
    assert_eq!(msgs(&mdoc(".Bd -literal\nx")), vec![".Bd without .Ed"]);
    assert_eq!(msgs(&mdoc(".El")), vec![".El without .Bl"]);
    assert_eq!(msgs(&mdoc(".It x")), vec![".It outside a list"]);
    assert_eq!(msgs(&mdoc(".Xr tpkg")), vec![".Xr tpkg without a section"]);
    assert_eq!(msgs(".Dt T 1\n.Sh NAME\n.Nm t\n.Nd d\n"), vec![".Dd is missing", ".Os is missing"]);
    assert_eq!(msgs(&mdoc(".Bl -tag -width Ds\n.It a\n.Sh NEXT")), vec![".Sh inside an open list or display"]);
    assert!(msgs(&mdoc("fine\n.Pp\n.Bl -bullet\n.It\nx\n.El")).is_empty());
}

#[test]
fn cross_references() {
    let p = render(&mdoc(".Xr tpkg 8 ,\n.Xr sources.list 5"), &PLAIN);
    assert_eq!(p.xrefs, vec![("tpkg".to_string(), "8".to_string(), 8), ("sources.list".to_string(), "5".to_string(), 9)]);
    assert_eq!(last(&mdoc(".Xr tpkg 8 ,\n.Xr sources.list 5")), "tpkg(8), sources.list(5)");
}

#[test]
fn escapes() {
    assert_eq!(last(&man(r"a\-b \(em c\e d \fBbold\fR \(co \(bu x\&. \*(lqq\*(rq \[aq]")), "a-b -- c\\ d bold (C) o x. \"q\" '");
    assert_eq!(last(&man(r"one\ two \s-1small\s0 \h'3'x \w'abc'")), "one two small    x 0");
    // a comment ends the line; \" inside a word too
    assert_eq!(last(&man("text \\\" comment\n.\\\" a comment line\nmore")), "text more");
    // unknown escapes print the character, unknown special characters nothing
    assert_eq!(last(&man(r"a\qb \(zzc")), "aqb c");
    assert_eq!(last(&man(r"\[u00E9]t\['e]")), "\u{e9}te");
}

#[test]
fn man_macros() {
    let b = body(&man(".B bold\n.I italic\n.BR alt (1),\n.RB [ -x ]\n.TP\n.B \\-a\nfirst\n.TP 4\nlongtag\nsecond\n.IP \\(bu 2\nitem\n.RS\ninner\n.RE\n.PP\nplain"));
    assert_eq!(b, vec![
        "DESCRIPTION",
        "       bold italic alt(1), [-x]",
        "       -a     first",
        "       longtag",
        "           second",
        "       o item",
        "         inner",
        "       plain",
    ]);
    let b = body(&man(".nf\n  two  spaces\n\tx\n.fi\nfilled\ntext"));
    assert_eq!(b, vec!["DESCRIPTION", "         two  spaces", "            x", "       filled text"]);
    // .SH and .B take their argument from the next line
    let b = body(&man(".SH\nNEXT LINE\n.B\nbold words\nroman"));
    assert_eq!(b[1..], ["NEXT LINE".to_string(), "       bold words roman".to_string()]);
    // .PD 0 removes the blank line between paragraphs
    let t = text(&man(".TP\na\nA\n.PD 0\n.TP\nb\nB\n.PD\n.TP\nc\nC"));
    assert!(t.contains("       a      A\n       b      B\n\n       c      C\n"), "{}", t);
}

#[test]
fn roff_conditionals_strings_and_macros() {
    assert_eq!(last(&man(".if n nroff\n.if t troff\n.ie t no\n.el yes")), "nroff yes");
    assert_eq!(last(&man(".ie n \\{\\\n.    ds X one\n.\\}\n.el \\{\\\n.    ds X two\n.\\}\n\\*X")), "one");
    assert_eq!(last(&man(".ds Aq '\n.ds long a string\nit\\*(Aqs \\*[long]")), "it's a string");
    assert_eq!(last(&man(".de Xx\nfirst=\\\\$1 second=\\\\$2\n..\n.Xx a \"b c\"")), "first=a second=b c");
    assert_eq!(last(&man(".if !'a'b' differ\n.if 'a'a' same\n.if 2>1 more\n.if 0 never")), "differ same more");
    assert_eq!(last(&man(".ig\nignored\n.B also\n..\nshown")), "shown");
}

#[test]
fn tables() {
    let b = body(&man(".TS\ntab(@);\nl l.\nName@Meaning\n_\na@first\nbbbb@second\n.TE\nafter"));
    assert_eq!(b[1], "       Name  Meaning");
    assert!(b[2].trim_start().starts_with("-----"));
    assert_eq!(&b[3..], ["       a     first", "       bbbb  second", "       after"]);
}

#[test]
fn mdoc_inline() {
    assert_eq!(last(&mdoc(".Nm\n.Op Fl ab\n.Op Fl o Ar file\n.Ar")), "t [-ab] [-o file] file ...");
    assert_eq!(last(&mdoc(".Fl o Ns Ar file ,\n.Ar key Ns = Ns Ar value .")), "-ofile, key=value.");
    assert_eq!(last(&mdoc(".Fl -long ,\n.Fl Fl ,\n.Fl\n.Fl a | b")), "--long, --, - -a | -b");
    assert_eq!(last(&mdoc(".Pa /etc/motd .\n.Dq quoted ,\n.Sq single ;\n.Pq paren :\n.Ql lit")), "/etc/motd.  \"quoted\", 'single'; (paren): 'lit'");
    assert_eq!(last(&mdoc(".Cm on | off\n.Oo Ar a Oc Ns Ar b\n.Ev HOME Ns /bin")), "on | off [a]b HOME/bin");
    // \& keeps a word from being a macro or punctuation
    assert_eq!(last(&mdoc(".Li \\&No way\n.Ql \\&.\n.Li No way")), "No way '.' way");
    assert_eq!(last(&mdoc("\\&.tshrc is a file.\nNext sentence.")), ".tshrc is a file.  Next sentence.");
    assert_eq!(last(&mdoc(".Sm off\n.Ar host : path\n.Sm on\n.Ar x")), "host:path x");
    assert_eq!(last(&mdoc(".Fx 14.0\nand\n.Bx 4.4 ,\n.Ux .")), "FreeBSD 14.0 and 4.4BSD, Unix.");
    assert_eq!(last(&mdoc(".Ex -std")), "The t utility exits 0 on success, and >0 if an error occurs.");
}

#[test]
fn mdoc_lists_and_displays() {
    let b = body(&mdoc(".Bl -tag -width Ds\n.It Fl a\nshort\n.It Fl -a-long-one Ar arg\nlong\n.El\n.Bl -bullet -compact\n.It\none\n.It\ntwo\n.El\n.Bl -enum -compact\n.It\nfirst\n.El"));
    assert_eq!(&b[3..], [
        "     -a      short",
        "     --a-long-one arg",
        "             long",
        "     o   one",
        "     o   two",
        "     1.   first",
    ]);
    let b = body(&mdoc("x\n.Bd -literal -offset indent\nif a; then\n\tb  c\n\\&.d\nfi\n.Ed\n.Dl tpkg update\ny"));
    assert_eq!(&b[3..], ["     x", "           if a; then", "                   b  c", "           .d", "           fi", "           tpkg update", "     y"]);
    let b = body(&mdoc(".Bl -column \"name\" \"meaning\"\n.It Sy Name Ta Sy Meaning\n.It a Ta first\n.El"));
    assert_eq!(&b[3..], ["     Name    Meaning", "     a       first"]);
    // an item head that goes on over several lines
    assert_eq!(last(&mdoc(".Bl -tag -width Ds\n.It Fl x Xo\n.Ar a\n.Ar b\n.Xc\nbody\n.El")), "-x a b  body");
}

#[test]
fn synopsis_layout() {
    let src = ".Dd December 22, 2026\n.Dt T 1\n.Os\n.Sh NAME\n.Nm prog\n.Nd test\n.Sh SYNOPSIS\n.Nm\n.Cm sub\n.Op Fl a\n.Nm\n.Cm other\n";
    assert_eq!(&body(src)[2..], ["SYNOPSIS", "     prog sub [-a]", "     prog other"]);
}

#[test]
fn name_section_for_whatis() {
    assert_eq!(name_line(include_str!("man/bsddemo.8")), Some((vec!["bsddemo".to_string(), "bsddemoctl".to_string()], "demonstration daemon".to_string())));
    assert_eq!(name_line(include_str!("man/pkgdemo.1")), Some((vec!["pkgdemo".to_string()], "convert archives between formats".to_string())));
    assert_eq!(name_line(include_str!("man/svcdemo.8")), Some((vec!["svcdemo".to_string()], "a service that answers on a socket".to_string())));
    assert_eq!(name_line(".TH X 1\n.SH NAME\na, b \\- two names\n.SH SYNOPSIS\nnot - this\n"), Some((vec!["a".to_string(), "b".to_string()], "two names".to_string())));
    assert_eq!(name_line("no page at all"), None);
    assert_eq!(so_target(".so man1/grep.1\n"), Some("man1/grep.1"));
    assert_eq!(so_target(".\\\" comment\n.so man8/timesync.8\n"), Some("man8/timesync.8"));
    assert_eq!(so_target(".Dd today\n.so x\n"), None);
}

/// Whatever is in the file, the formatter must not panic or loop: pages
/// come from packages.
#[test]
fn garbage_does_not_panic() {
    struct Rng(u64);
    impl Rng { fn next(&mut self, n: usize) -> usize { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 % n as u64) as usize } }
    let words = [".Sh", ".Ss", ".Bl", "-tag", "-width", "-column", "-offset", "indent", ".It", ".El", ".Bd", "-literal", ".Ed", ".Xo", ".Xc", "Xo", "Xc",
        ".Nm", ".Fl", "Fl", "Ar", "Op", "Oo", "Oc", "Ns", "Pf", "Ap", "Xr", ".Xr", "Ta", ".Rs", ".Re", ".%A", ".Dl", ".D1", ".Pp", ".Sm", "off", "on",
        ".TH", ".SH", ".SS", ".TP", ".TQ", ".IP", ".RS", ".RE", ".HP", ".B", ".BR", ".nf", ".fi", ".PD", "0", ".SY", ".OP", ".YS", ".UR", ".UE",
        ".TS", ".TE", "tab(@);", "l l.", "T{", "T}", "_", ".de", "..", ".if", ".ie", ".el", "n", "t", "\\{", "\\}", "\\{\\", ".ds", ".in", "+4n", ".sp", "99999999999",
        "\\fB", "\\fP", "\\(", "\\[", "\\*", "\\*(", "\\n", "\\s", "\\h'", "\\w'", "'", "\"", "\\", "\\c", "\\$1", "\\&", ".", ",", "(", ")", "|", "x", "word", "\t", "\u{e9}", "8", "-"];
    let mut r = Rng(0x2545F4914F6CDD1D);
    for round in 0..4000 {
        let mut s = String::new();
        if round % 2 == 0 { s.push_str(".Dd x\n.Dt T 1\n.Os\n"); } else { s.push_str(".TH T 1\n"); }
        for _ in 0..r.next(60) {
            s.push_str(words[r.next(words.len())]);
            s.push(match r.next(4) { 0 => '\n', _ => ' ' });
        }
        let w = 20 + r.next(100);
        let p = render(&s, &Options { width: w, ansi: round % 3 == 0, os: "x" });
        assert!(p.text.len() < 1 << 20);
        name_line(&s);
    }
}
