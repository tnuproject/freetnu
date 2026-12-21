# Contributing to FreeTNU

FreeTNU is open source under the BSD 2-Clause license. Contributions are
welcome as pull requests on <https://github.com/tnuproject/freetnu>; package
recipes go to <https://github.com/tnuproject/universev2>.

## Getting started

```bash
rustup target add x86_64-unknown-none
make iso && make run        # minimal edition (build/freetnu.iso) in QEMU
```

## Testing

- `tools/qemu_script.py <iso> <script>` boots the ISO in QEMU and drives the
  serial console from a small script (WAIT / SEND / SLEEP / MON lines), so
  changes can be checked without a screen. See `docs/testing.md`.
- Boot menu entry **"WiFi test radio"** (`wlansim` on the kernel command line)
  adds a simulated 802.11 radio with a WPA2 and an open access point, to test
  the wireless stack and the `wifi` tool without hardware.
- `ktrace <command>[:syscall,...]` logs the syscalls of matching processes to
  the kernel log (`dmesg`), the quickest way to see why a Linux binary fails.

## Rules

- Kernel code is `no_std` Rust; keep `unsafe` small and commented.
- Never commit secrets. The OTA signing key (`keys/freetnu-ota.key`, kept as the
  `FREETNU_OTA_KEY` Actions secret) and the universev2 key are git-ignored on purpose.
- Code adapted from another project must keep its license notice and be
  listed in `NOTICE.md`. BSD/ISC/MIT code is fine; GPL code is not accepted in
  the kernel.
- Describe what you tested (QEMU, which machine) in the pull request.
