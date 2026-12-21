# Load the firmware's ACPI tables into the kernel's AML interpreter: batteries,
# AC adapter, lid switch, Fn hotkeys, keyboard backlight and I2C touchpads
# depend on it. Skipped with acpi.aml=0 on the kernel command line, in safe
# mode (noxhci), and after a boot that stopped while loading it: the marker
# below is written to disk first and removed once loading worked.
grep -q -w acpi.aml=0 /proc/cmdline && exit 0
grep -q -w noxhci /proc/cmdline && exit 0
test -e /var/lib/acpi/loading && echo "acpi: the previous boot stopped while loading the ACPI drivers, so they stay off (to retry: sudo rm /var/lib/acpi/loading)" && exit 0
mkdir -p /var/lib/acpi
echo 1 > /var/lib/acpi/loading
sync
echo 1 > /sys/firmware/acpi/aml
rm -f /var/lib/acpi/loading
sync
