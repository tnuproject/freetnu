# graphical login (only with the sddm package: the desktop ISO, or tpkg install sddm)
test -x /usr/bin/sddm || exit 0
test -e /etc/sddm.conf.d/10-freetnu.conf || exit 0
# wait for tnu-logind on the system bus
sleep 2
exec /usr/bin/sddm
