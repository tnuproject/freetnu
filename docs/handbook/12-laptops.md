# Laptops

## Battery

The battery in the panel shows the charge. A click on it shows the time left,
the health of the battery (what it still holds of what it held when new) and
the **power profile**:

| Profile | |
|---|---|
| Power Save | longer on battery: lower clock, quiet fans |
| Balanced | the usual one |
| Performance | as fast as possible |

On ASUS laptops the profile also sets the fans, like Fn+F.

**Stop charging at 80 %** makes a battery last for more years. If your laptop
can do it, the setting is in System Settings → Power Management → Advanced.
FreeTNU sets it again at every start.

In a terminal:

    cat /sys/class/power_supply/BAT0/capacity
    echo 80 | sudo tee /sys/class/power_supply/BAT0/charge_control_end_threshold

## Screen, keyboard, lid

Brightness, volume and the light of the keyboard follow the Fn keys, and are in
the panel. What closing the lid, pressing the power button and leaving the
computer alone do is in System Settings → Power Management, separately for
battery and mains.

## Sleep

`Sleep` in the menu, closing the lid, or:

    echo mem | sudo tee /sys/power/state

Any key, the lid or the power button wakes the computer. `cat
/sys/power/mem_sleep` shows how deep it can sleep: `deep` cuts the power of
everything but the memory, `s2idle` stops the work and lets the processor and
the devices switch themselves off, which costs about as little if every one of
them does. If the computer gets warm or loses much charge while it sleeps:

    sudo dmesg | grep PM:

`awake after … C10 … S0ix …` says for how much of the time the processor and the
whole platform were off, and `the platform has … conditions; not met:` which
device kept them from it.

## Touchpad

Tapping, scrolling with two fingers and gestures work with touchpads that
follow Microsoft's Precision standard, which is nearly every one since 2016.
The settings are in System Settings → Touchpad. If yours is dead:

    cat /proc/driver/touchpad

shows how far the kernel came, and is what a report needs.

## Two graphics chips

Laptops with an NVIDIA chip next to Intel's use Intel's for the screen. The
other can be switched off to save power:

    sudo invidio power off --boot
