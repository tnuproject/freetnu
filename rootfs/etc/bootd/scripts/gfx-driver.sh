# Start the kernel's driver for the GPU of the display, if this system has
# one for it: the image is in /lib/modules/freetnu and the kernel picks it by
# the PCI id (it does nothing with gfx=safe or nomodeset on its command line,
# the "safe graphics" entry of the boot menu). Until a driver has attached,
# and whenever one fails, the display stays on the firmware's framebuffer.
#
# A driver that hangs the machine while it starts would do so at every boot:
# the marker below is written to disk first and removed once the kernel is
# back, and a boot that finds it leaves the driver off. (With another kernel it
# is another driver, which gets its own try.) A driver that merely fails is given
# up by the kernel, which goes on.
#
# One that starts and leaves the screen black would do that at every boot too:
# the first time with a kernel it is on trial (trying) until somebody logs in at
# this computer (good). A boot that finds the trial open leaves it off.
L=/proc/sys/kernel/kmod_load
test -e $L || exit 0
test -e /lib/modules/freetnu/modules.pci || exit 0
M=/var/lib/gfx/loading
K=$(uname -r)
test "$(cat $M 2>/dev/null)" = "$K" && echo "gfx: the previous boot stopped while the GPU driver was starting, so it stays off (to retry: sudo rm $M)" && exit 0
T=/var/lib/gfx/trying
test "$(cat $T 2>/dev/null)" = "$K" && echo "gfx: nobody logged in after the GPU driver was started for the first time, so it stays off (to retry: sudo rm $T)" && exit 0
mkdir -p /var/lib/gfx
echo "$K" > $M
sync
echo @gfx > $L
r=$?
rm -f $T
test $r = 0 && test "$(cat /var/lib/gfx/good 2>/dev/null)" != "$K" && test ! -e /etc/freetnu/live && echo "$K" > $T
rm -f $M
sync
dmesg | grep -E "(kmod|gpu): " | tail -4
exit $r
