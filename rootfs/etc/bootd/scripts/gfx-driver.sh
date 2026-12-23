# Start the kernel's driver for the GPU of the display, if this system has
# one for it: the image is in /lib/modules/freetnu and the kernel picks it by
# the PCI id (it does nothing with gfx=safe or nomodeset on its command line,
# the "safe graphics" entry of the boot menu). Until a driver has attached,
# and whenever one fails, the display stays on the firmware's framebuffer.
#
# A driver that hangs the machine while it starts would do so at every boot:
# the marker below is written to disk first and removed once the kernel is
# back, and a boot that finds it leaves the driver off.
L=/proc/sys/kernel/kmod_load
test -e $L || exit 0
test -e /lib/modules/freetnu/modules.pci || exit 0
M=/var/lib/gfx/loading
test -e $M && echo "gfx: the previous boot stopped while the GPU driver was starting, so it stays off (to retry: sudo rm $M)" && exit 0
mkdir -p /var/lib/gfx
echo 1 > $M
sync
echo @gfx > $L
r=$?
rm -f $M
sync
dmesg | grep -E "(kmod|gpu): " | tail -4
exit $r
