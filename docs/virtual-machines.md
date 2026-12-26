# FreeTNU in virtual machines

FreeTNU runs as a guest of KVM/QEMU (libvirt, Proxmox, OpenStack and the
clouds built on them) with paravirtual VirtIO devices only: no emulated SATA
controller or Intel network card is needed to install it or to boot it.

## Devices

| Device | PCI ID | In FreeTNU |
|---|---|---|
| virtio-blk | 1af4:1001, 1af4:1042 | `/dev/vda`, `/dev/vdb`…, partitions `/dev/vda1`… (major 254, 16 minors a disk) |
| virtio-scsi | 1af4:1004, 1af4:1048 | disks as `/dev/sda`, `/dev/sdb`… (kind `SCSI` in `lsblk` and the installer) |
| virtio-net | 1af4:1000, 1af4:1041 | `vtnet0`, `vtnet1`… |
| virtio-rng | 1af4:1005, 1af4:1044 | feeds `/dev/urandom` and `getrandom()` |

Each driver works with both PCI transports of the VirtIO specification:

- **VirtIO 1.x ("modern")**, found through the vendor capabilities of the PCI
  function; the only one a non-transitional device has (`disable-legacy=on`
  in QEMU, the default behind a PCIe root port, and what most clouds present).
- **Legacy** (the I/O port interface of VirtIO 0.9.5), for transitional devices
  whose modern interface is switched off (`disable-modern=on`) and for old
  hypervisors.

A transitional device that offers both is driven through the modern one. The
kernel log says which was used: `dmesg | grep -E 'vt(blk|scsi|net|rng)'`.

### virtio-blk

- Capacity, logical block size (512 to 4096 bytes: 4Kn disks work) and the
  serial number (`serial=` in QEMU), reported in the kernel's disk list like
  those of SATA and NVMe disks.
- Read-only disks (`readonly=on`): `BLKROGET` reports them, writes fail with
  `EPERM` without reaching the host, `mount` mounts them read-only.
- Writes are flushed to the host's storage on `sync`/`fsync` when the device
  has a write cache (VIRTIO_BLK_F_FLUSH).
- The device's limits for one request (SIZE_MAX, SEG_MAX) are honoured; a
  request carries up to 256 KiB.
- Host I/O errors arrive as `EIO`. A request the host never completes (30 s)
  resets the device; I/O after that works again if the host does.

Linux gives virtio-blk whatever dynamic major number is free, usually 254 or
252. FreeTNU always uses 254.

### virtio-scsi

The adapter's targets (up to 256) are scanned once at boot with REPORT LUNS;
every direct-access logical unit becomes a disk. Capacity comes from READ
CAPACITY(10) or (16), so disks beyond 2 TiB work; write protection from MODE
SENSE; the serial number and the transfer limit from the vital product data
pages 80h and B0h. This is the disk interface of Google Compute Engine and of
OpenStack images with `hw_scsi_model=virtio-scsi`.

### virtio-net

- MAC address from the device; link state from the device (`ifconfig` shows
  `RUNNING` only while the host side is up).
- MTU from the host when it dictates one below 1500 (VIRTIO_NET_F_MTU; cloud
  overlay networks).
- Mergeable receive buffers. No checksum or segmentation offload is
  negotiated: every packet is checksummed by FreeTNU's own stack.
- One queue pair, polled from the timer tick (1 ms).

### virtio-rng

64 bytes from the host are stirred into the kernel's generator at boot and
every 10 seconds after. The boot waits at most 100 ms for the first bytes: a
host without entropy does not delay it, and what arrives later is still used.

## A machine with VirtIO devices only

```
qemu-img create -f qcow2 freetnu.qcow2 20G
qemu-system-x86_64 -M q35 -accel kvm -cpu host -smp 4 -m 4G \
    -drive file=freetnu.qcow2,if=none,id=disk0 -device virtio-blk-pci,drive=disk0,serial=root \
    -netdev user,id=net0,hostfwd=tcp::2222-:22 -device virtio-net-pci,netdev=net0 \
    -device virtio-rng-pci \
    -cdrom FreeTNU-<version>-x86_64-server.iso
```

Install with `sysinstall` (or `sysinstall --auto /dev/vda --user NAME
--password PW --root-password PW`), then start the same machine without
`-cdrom`. For UEFI add
`-drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE.fd`
(the path depends on the distribution); SeaBIOS and OVMF both boot from
virtio-blk and virtio-scsi disks.

With virtio-scsi instead of virtio-blk the disk is `/dev/sda`:

```
    -device virtio-scsi-pci,id=scsi0 \
    -drive file=freetnu.qcow2,if=none,id=disk0 -device scsi-hd,drive=disk0,bus=scsi0.0
```

The same in libvirt's domain XML:

```xml
<disk type='file' device='disk'>
  <driver name='qemu' type='qcow2'/>
  <source file='/var/lib/libvirt/images/freetnu.qcow2'/>
  <target dev='vda' bus='virtio'/>
</disk>
<interface type='network'>
  <source network='default'/>
  <model type='virtio'/>
</interface>
<rng model='virtio'>
  <backend model='random'>/dev/urandom</backend>
</rng>
```

(`virt-install --disk bus=virtio --network model=virtio --rng /dev/urandom`.)
The installed system finds its root filesystem by partition UUID, so the same
disk boots whether it is attached as virtio-blk, virtio-scsi, SATA or NVMe.

## Known limits

- **Polled, one request at a time.** Reads wait for the device; what is
  written to virtio-blk waits in a line of its own while programs go on, as on
  NVMe and SATA (virtio-scsi: not yet). There are no VirtIO interrupts (MSI-X)
  and no multiqueue. Throughput is far below Linux's on the same host.
- **No hot-plug.** Disks and network cards present at boot are used; a disk
  attached to a running machine (or resized) is seen after a reboot.
- **No discard** (`fstrim`), no write-zeroes: thin-provisioned images do not
  shrink when files are deleted.
- **virtio-scsi**: disks only. CD-ROM drives, tapes and SCSI pass-through are
  not supported (the live ISO itself boots from any CD drive: it is loaded
  into memory by the boot loader).
- **virtio-net**: no offloads (checksum, TSO, GRO), one queue, MTU at most 1500.
- **Not supported yet**: virtio-balloon, virtio-console, virtio-gpu (the
  display is the firmware's framebuffer on the emulated VGA card, QEMU's
  default), virtio-fs/9p, virtio-vsock, packed virtqueues, the
  VirtIO MMIO transport (microVMs such as Firecracker), Xen and Hyper-V
  paravirtual devices, a guest agent, cloud-init.
- **Confidential guests** (SEV, TDX) are not supported: the drivers assume
  that guest memory is shared with the host as it is.

## Testing

`tests/qemu/virtio_test.py` boots machines for every device and transport;
see `docs/testing.md`. Two kernel command line options exist for it: they
force paths that QEMU's devices do not take by themselves.

| Option | Effect |
|---|---|
| `vtnet_rxbuf=N` | virtio-net receive buffers of N bytes (64 to 2048) when the device merges buffers: a frame then arrives in several |
| `vtblk_seg=N` | virtio-blk data buffers of at most N bytes, as with a device that sets a small SIZE_MAX: every request becomes a long descriptor chain |

All of this was tested under QEMU's emulation (TCG). It has not been run on
KVM, on a cloud provider or under another hypervisor yet.
