# graphical login (only with the sddm package: the desktop ISO, or desktop-install)
test -x /usr/bin/sddm || exit 0
test -e /etc/sddm.conf.d/10-freetnu.conf || exit 0
# the sddm package's own PAM files expect Linux (pam_unix, elogind): use FreeTNU's
for f in /usr/share/freetnu/pam.d/*; do cp "$f" /etc/pam.d/; done
# wait for tnu-logind on the system bus
sleep 2
exec /usr/bin/sddm
