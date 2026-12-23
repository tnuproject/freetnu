# Writing manual pages

Every program and configuration file of the base system has a manual page in
`rootfs/usr/share/man/man<section>/<name>.<section>`; `make check-man` fails
when one is missing. This file is the house style. `man 7 mdoc` on a running
system is the reference of the language.

## Rules

1. **The source is the authority.** Every option, default, path, environment
   variable, message and exit status in a page comes from reading the program,
   not from what the Linux or BSD tool of that name does. If the program lacks
   something people expect (`id` takes no options), the page says so in a
   COMPATIBILITY section. Nothing planned or half-working is described as
   working.
2. **Terse.** A small tool gets a short page. No introductions, no marketing,
   no "simply", no "powerful". Present tense, third person: "`ls` lists".
3. **mdoc(7)**, not man(7) macros: semantic markup (`.Fl`, `.Ar`, `.Pa`,
   `.Xr`), as in FreeBSD.
4. One sentence per source line where convenient; a new sentence always
   starts a new line.
5. Sections: 1 commands for everyone, 5 file formats and configuration,
   7 overviews, 8 administration commands and daemons.

## Skeleton

```
.\" FreeTNU manual page. BSD 2-Clause license, see LICENSE in the source tree.
.Dd December 22, 2026
.Dt TPKG 8
.Os
.Sh NAME
.Nm tpkg
.Nd package manager
.Sh SYNOPSIS
.Nm
.Cm install
.Op Fl y
.Ar package ...
.Nm
.Cm remove
.Ar package ...
.Sh DESCRIPTION
.Nm
installs ...
.Pp
The options are as follows:
.Bl -tag -width Ds
.It Fl y
Do not ask.
.It Fl o Ar file
Write to
.Ar file .
.El
.Sh ENVIRONMENT
.Bl -tag -width Ds
.It Ev TPKG_ROOT
...
.El
.Sh FILES
.Bl -tag -width Ds -compact
.It Pa /etc/tpkg/sources.list
Repositories; see
.Xr sources.list 5 .
.El
.Sh EXIT STATUS
.Ex -std
.Sh EXAMPLES
Install two packages without a question:
.Pp
.Dl tpkg install -y nano htop
.Sh DIAGNOSTICS
.Bl -diag
.It "tpkg: %s: signature does not verify"
The index was not signed by a key in
.Pa /etc/tpkg/keys .
.El
.Sh COMPATIBILITY
Differences from the tool of the same name elsewhere.
.Sh SEE ALSO
.Xr tnusnap 8 ,
.Xr sources.list 5
.Sh HISTORY
.Sh BUGS
```

Section order: NAME, SYNOPSIS, DESCRIPTION, ENVIRONMENT, FILES, EXIT STATUS,
EXAMPLES, DIAGNOSTICS, COMPATIBILITY, SEE ALSO, STANDARDS, HISTORY, BUGS; leave
out the ones with nothing to say. `.Ex -std` only when the program really
exits 0 on success and greater than 0 on any error; otherwise list the values.
A page for a file (section 5) has the path in SYNOPSIS (`.Nm /etc/tnufw.conf`)
and describes the syntax line by line, with a complete example file in
EXAMPLES (`.Bd -literal -offset indent` ... `.Ed`). SEE ALSO is sorted by
section, then by name, entries separated by ` ,` and no period at the end.

## Markup

| Meaning | Macro | Prints |
|---|---|---|
| option | `.Fl a`, `.Fl -long`, `.Fl o Ar file` | **-a**, **--long**, **-o** _file_ |
| optional | `.Op Fl v`, `.Op Ar file ...` | [**-v**], [_file ..._] |
| argument, placeholder | `.Ar name` | _name_ |
| subcommand, keyword typed as is | `.Cm install` | **install** |
| shell builtin, interactive command | `.Ic cd` | **cd** |
| the page's own program | `.Nm` | **name** |
| file name | `.Pa /etc/passwd` | _/etc/passwd_ |
| environment variable | `.Ev PATH` | PATH |
| variable (shell, configuration key) | `.Va Channel` | _Channel_ |
| constant, signal, errno | `.Dv SIGTERM`, `.Er ENOENT` | SIGTERM |
| literal text | `.Li text`, `.Ql text`, `.Dq text` | text, 'text', "text" |
| emphasis, strong | `.Em`, `.Sy` | _text_, **text** |
| other page | `.Xr tpkg 8` | **tpkg**(8) |
| one command line | `.Dl tpkg update` | indented line |
| several literal lines | `.Bd -literal -offset indent` ... `.Ed` | |
| paragraph | `.Pp` | blank line |
| subsection | `.Ss Title` | |
| tagged list | `.Bl -tag -width Ds` / `.It tag` / `.El` | |
| bullets, numbers | `.Bl -bullet`, `.Bl -enum` | |
| table | `.Bl -column "first" "second"` / `.It a Ta b` | |

Punctuation after a macro argument is a separate word: `.Pa /etc/motd .`,
`.Fl a , Fl b`. `Ns` removes the space: `.Fl o Ns Ar file` prints **-o**_file_,
`.Ar key Ns = Ns Ar value` prints _key_=_value_.

## Traps

- A word that is a macro name (`No`, `At`, `In`, `Em`, `Li`, `Pa`, `Ar`, `Op`,
  `Ns`, `Fl`, `Ic`, `Cm`, `Ev`, `Va`, `Ad`, `An`, `Ap`, `Pf`, `Ta`, `St`, `Ux`,
  `Bx`, `Fx`, `Nx`, `Ox`, `Dx`, `Lk`, `Mt`, `Ms`, `Tn`, `Ot`, `Fr`, `Ft`, `Fa`,
  `Fn`, `Fo`, `Fc`, `Vt`, `Sx`, `Sy`, `Lb`, `Cd`, `Ql`, `Dq`, `Sq`, `Pq`, `Qq`,
  `Bq`, `Aq`, `En`, `Es`, `Tg`, `Dl`, `Dv`, `Er`, `Eo`, `Ec`, `Xo`, `Xc`, `Xr`
  and the other two-letter enclosures) as an **argument on a macro line** is
  taken as that macro. Write `\&No`. Plain text lines are not affected.
- A text line must not begin with `.` or `'`: start it with `\&`
  (`\&.tshrc is read ...`). This also holds inside `.Bd -literal`.
- A backslash is written `\e` everywhere, also in literal displays
  (`echo \en`). A literal double quote inside a quoted argument is `""`;
  as a separate argument it is `\&"`.
- A comment is `.\"` at the start of a line.
- `|` alone as an argument is an "or" bar in the roman font:
  `.Cm on | off`. To quote punctuation as text: `.Ql \&.` and `.Ql \&;`.
- Arguments with blanks need quotes: `.It "error: no such unit"`,
  `.Dl "echo a  b"`.
- Close every `.Bl` with `.El` and every `.Bd` with `.Ed` before the next
  `.Sh`.

## Another name for a page

`egrep` is documented in grep(1). List every name in NAME of the main page

```
.Nm grep ,
.Nm egrep
.Nd print lines that match a pattern
```

and create `man1/egrep.1` with the single line `.so man1/grep.1`.

## Checking

```
rustc --edition 2021 -O tools/manhost.rs -o build/manhost     # once
build/manhost lint rootfs/usr/share/man/man8/tpkg.8           # unknown macros, open lists
build/manhost render rootfs/usr/share/man/man8/tpkg.8 | less  # read what you wrote
make check-man                                                # everything: coverage, lint, cross references
```

`tools/man-exceptions.txt` lists installed programs that deliberately have no
page and pages of other packages that base pages may refer to.
