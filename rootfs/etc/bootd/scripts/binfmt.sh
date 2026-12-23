# tell the kernel which program runs which format: rules in
# /usr/lib/binfmt.d (packages) and /etc/binfmt.d (the administrator; a file of
# the same name replaces the package's)
R=/proc/sys/fs/binfmt_misc/register
test -e $R || exit 0
for f in /usr/lib/binfmt.d/*.conf /etc/binfmt.d/*.conf; do
    test -f "$f" || continue
    case "$f" in /usr/lib/*) test -e "/etc/binfmt.d/$(basename "$f")" && continue ;; esac
    grep -v '^[#;]' "$f" | while read -r rule; do
        test -n "$rule" || continue
        n=$(printf '%s' "$rule" | cut -d: -f2)
        test -e "/proc/sys/fs/binfmt_misc/$n" && echo -1 > "/proc/sys/fs/binfmt_misc/$n"
        printf '%s' "$rule" > $R || echo "binfmt: $f: rule $n refused"
    done
done
exit 0
