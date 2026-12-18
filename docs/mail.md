# Mail from the shell: `mail`

`mail` (also `mailx`) is a BSD mailx-style mail program.

## Local mail

```
echo "the backup finished" | mail -s "backup" alice
mail                       # read your mailbox, /var/mail/$USER
mail -H                    # list headers only
mail -f ~/mbox             # read another mbox file
```

Local recipients are a user name, `user@localhost` or `user@<hostname>`.
Delivery goes through `/usr/libexec/mail.local`, a small setuid delivery
agent like the BSDs' mail.local(8): it stamps the real sender (it cannot be
forged), refuses symlinked or foreign-owned mailboxes and creates mailboxes
owned by the recipient with mode 0600.

### Reader commands

| Command | |
|---|---|
| Enter, `n` | next message |
| `<n>`, `p [n]` | show message n |
| `-` | previous |
| `d [n]` / `u <n>` | delete / undelete |
| `r [n]` / `R [n]` | reply / reply to all |
| `m <address>` | write a new message |
| `s [n] file` | append the message (mbox) to a file (default `~/mbox`) |
| `w [n] file` | append only the decoded text |
| `h` | headers |
| `f` | fetch new IMAP mail |
| `q` | quit and save changes; `x` quits without changes |

Messages are shown decoded: quoted-printable and base64 bodies, RFC 2047
encoded subjects and names, the text part of multipart mail, HTML reduced to
text; attachments are listed.

## Sending

```
mail -s "Subject" -c cc@example.com -a report.pdf someone@example.com < body.txt
mail someone@example.com            # asks for Subject/Cc, body ends with "." or Ctrl-D
```

Non-ASCII subjects are encoded (RFC 2047); bodies are UTF-8; `-a` adds MIME
attachments. A copy of each internet message goes to `~/sent`.

## Internet accounts (SMTP and IMAP)

```
sudo tpkg install curl     # TLS client used for SMTP/IMAP
mail setup                 # address, servers (presets for Gmail, Outlook, Yahoo, iCloud, Libero, GMX, Fastmail, Proton Bridge)
mail test                  # checks the IMAP and SMTP logins
mail fetch                 # downloads unseen messages into your mailbox
```

- SMTP: STARTTLS on port 587 (required, never plain text), implicit TLS on 465.
- IMAP: TLS on 993; `fetch` downloads UNSEEN messages and the server marks
  them as seen.
- Settings live in `~/.config/mail/account` (mode 0600). The password is
  stored there in clear text, protected only by the file permissions: use
  an *app password*, not your main password (Gmail, Outlook, Yahoo and iCloud
  require one anyway). It never appears on a command line: curl gets it
  through a temporary 0600 netrc file that is deleted right after.

Limits: no OAuth2 login (use app passwords), no local spam filtering, no
PGP/S-MIME yet.
