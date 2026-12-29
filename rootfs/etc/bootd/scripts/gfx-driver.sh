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
# this computer (good). A boot that finds the trial open leaves it off, and a
# login then says nothing about it: the next boot tries once more (again), as
# the computer may just have been turned off at the login screen, and after
# that it stays off. A desktop that sees its pictures stand still writes the
# kernel's name into bad.
#
# amdgpu and radeon have not been seen at work on a real card: the kernel starts
# them where /etc/gfx.conf says so (amdgpu=on), or gfx=amdgpu on its command line.
# Radeon HD 5450 to 8350 (Cedar) are tried without being asked for; radeon=off
# in that file leaves them alone.
L=/proc/sys/kernel/kmod_load
test -e $L || exit 0
test -e /lib/modules/freetnu/modules.pci || exit 0
M=/var/lib/gfx/loading
K=$(uname -r)
test "$(cat $M 2>/dev/null)" = "$K" && echo "gfx: the previous boot stopped while the GPU driver was starting, so it stays off (to retry: sudo rm $M)" && exit 0
T=/var/lib/gfx/trying
A=/var/lib/gfx/again
B=/var/lib/gfx/bad
if test "$(cat $T 2>/dev/null)" = "$K"; then
    if test "$(cat $A 2>/dev/null)" = "$K"; then
        mv $T $B; rm -f $A
    else
        mv $T $A; sync
        echo "gfx: nobody logged in after the GPU driver was started for the first time, so it is off this time; the next start tries it once more"
        exit 0
    fi
    sync
fi
test "$(cat $B 2>/dev/null)" = "$K" && echo "gfx: the GPU driver was started before and its pictures did not appear, or nobody logged in, so it stays off (to retry: sudo rm $B)" && exit 0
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
