# Optional distribution sets chosen in sysinstall (like FreeBSD's "src" and
# the offline package set): downloaded on the first boots once the network
# is up, then this job removes itself. Progress: /var/log/firstboot-fetch.log
test -e /etc/firstboot-fetch || exit 0
sleep 20
tries=0
until tpkg update >/dev/null 2>&1; do
    tries=$((tries + 1))
    test $tries -gt 120 && exit 0
    sleep 30
done
if grep -q '^mirror' /etc/firstboot-fetch; then
    echo "== tpkg mirror (offline repository in /var/tpkg/repo)" >> /var/log/firstboot-fetch.log
    tpkg mirror /var/tpkg/repo >> /var/log/firstboot-fetch.log 2>&1 || exit 0
fi
if grep -q '^src' /etc/firstboot-fetch; then
    echo "== tpkg src (/usr/src/freetnu)" >> /var/log/firstboot-fetch.log
    tpkg src /usr/src/freetnu >> /var/log/firstboot-fetch.log 2>&1 || exit 0
fi
rm -f /etc/firstboot-fetch
echo "== done" >> /var/log/firstboot-fetch.log
