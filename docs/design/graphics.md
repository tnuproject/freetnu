# Graphics drivers: design

Hardware-accelerated graphics for Intel, AMD and (later) NVIDIA GPUs by
running OpenBSD's port of the Linux DRM stack inside FreeTNU, unchanged, on
top of the OpenBSD kernel interfaces it was written for.

Status words used here and in every other document, never mixed:
**compiles** / **links and attaches in code** / **ran in QEMU** / **ran on
hardware**. At the time of writing nothing in this file has run on hardware.

## 1. What is taken, and from where

Source: `sys/dev/pci/drm` of github.com/openbsd/src at commit
`31e1b984b052100e20f9d389c2252196c2b8bb1c` (the pin; `tools/drm_sync.py`
refuses another tree unless told). DRM core with GEM, TTM, the scheduler,
atomic KMS, PRIME, sync files and syncobj; `i915` (OpenBSD: inteldrm), `amd`
(amdgpu), `radeon` (radeondrm). The driver code is MIT, OpenBSD's Linux
compatibility headers (`drm/include`) and `drm_linux.c` are ISC: both fit
FreeTNU's BSD licence. Two drivers that OpenBSD does not have come from Linux:
section 12.

Measured with `/usr/bin/clang --target=x86_64-unknown-openbsd -ffreestanding
-mcmodel=kernel -mno-sse... -D_KERNEL -DMULTIPROCESSOR` against OpenBSD's own
headers, no source changed:

| part | C files | compile | alloc size of the objects (-O2) |
|---|---|---|---|
| DRM core + TTM + scheduler | 100 | 100 | 0.62 MiB |
| i915 | 295 | 295 | 2.17 MiB |
| radeon | 99 | 99 | 1.25 MiB |
| amdgpu (without the unused SI/CIK/DC-SI options) | 795 | 795 | 8.26 MiB |

What the build needs besides the sources: 20 one-line headers that OpenBSD's
`config(8)` would generate (`acpi.h`: `#define NACPI 1` ...), `-DI915` for the
i915 files (Linux's i915 Makefile passes it; the headers in OpenBSD's tree
test it too), `-msse -msse2` for the 63 display-mode-library files of amdgpu
that compute in floating point (they run between `fpu_kernel_enter/exit`).

Together the objects import **237 symbols** (162 for the core alone) and
include 143 headers (1.6 MB) from outside the DRM directory. That, not the
1289 files, is the size of the port: section 3.

### Decision: OpenBSD's real headers, not rewritten ones

The first plan had the compatibility layer write its own `sys/*.h`. The
drivers reach into `struct proc`, `struct device`, `struct vm_page`,
`struct mutex`, `struct timeout` and hundreds of macros; with OpenBSD's real
machine-independent headers every driver file stays byte-identical to
OpenBSD's and an update is a re-sync, with rewritten headers each of those
uses is a place to diverge. So: one include root with OpenBSD's MI headers
unchanged (kbase owns it), a forked `machine/` for FreeTNU (`curcpu()` must
not assume OpenBSD's `%gs` layout; `pmap.h`, `intr.h`, `mutex.h`, `bus.h`),
and the *functions* implemented for FreeTNU.

### Decision: what is committed

The closure of what the four parts compile from (sources plus every header
they include, computed from clang's dependency files):

| | files | bytes |
|---|---|---|
| core + TTM + scheduler | 558 | 5.8 MB |
| i915 | 1165 | 12.7 MB |
| radeon | 571 | 9.3 MB |
| amdgpu | 2683 | 488 MB (92 register headers over 1 MB make 407 MB of it) |

`tools/drm_sync.py pull` copies exactly that closure from an OpenBSD tree at
the pinned commit into `kernel/compat/bsd/dev/pci/drm/`: the place the files
have below OpenBSD's `sys/`, inside the include root the kernel's other
OpenBSD code uses (`kernel/compat/bsd`, kept by `tools/bsd_sync.py`), so that
`files.drm` and every `#include` mean what they mean in OpenBSD. The list of
files and the commit are in `kernel/compat/bsd/dev/pci/drm/SYNC`. Core, i915
and radeon are copied as they are. amdgpu's register lists
(`amd/include/asic_reg/`, 372 files, 437 MiB) are committed *pruned*: a
`#define` stays if a file of the driver names it, if a kept definition is
made of it, or if the compiler asks for it (names pasted together by macros).
Every other line stays, the copyright headers among them, and the cut is
accepted only if all objects are bit-for-bit the same as when built from
OpenBSD's tree (`drm_sync.py verify`); otherwise the script fails. As built:
3322 files copied, 372 register lists cut to 47.6 MiB, 105 MiB in all, 1289
of 1289 objects identical.

No network is needed at build time, on a developer machine or in CI. Our own
changes to copied files, where one cannot be avoided, are
`#ifdef __FreeTNU__` blocks (the rule of `bsd_sync.py`), listed by
`drm_sync.py changes`; `drm_sync.py check` fails when a file differs from
OpenBSD's outside such a block. `drm_sync.py build` compiles the four parts
and prints files compiled / total and code sizes; `symbols` lists what each
part needs from the rest of the kernel; `ids` the PCI ids each driver
attaches to.

### Decision: driver images, not one kernel

The kernel is 3.2 MB and one binary for every edition; the four parts are
12.3 MiB. They are therefore not linked into it. The build produces
position-independent images:

    /lib/modules/freetnu/drm.kmod      core, TTM, scheduler, the uvm/acpi/i2c/wscons glue of section 3
    /lib/modules/freetnu/i915.kmod     radeon.kmod     amdgpu.kmod
    /lib/modules/freetnu/bochs.kmod    the test driver for QEMU (section 9)
    /lib/modules/freetnu/modules.pci   id table: vendor device-range image, generated from the drivers' own tables

installed by the desktop edition's root file system only. An Intel laptop
then carries 2.8 MiB of driver, an AMD one 8.9 MiB, a server none.

The loader (Rust, `kernel/src/kmod.rs`) and its rules:

- **Format.** ELF `ET_DYN`, linked with `-shared -z now -z text
  -z separate-code`; relocations `R_X86_64_RELATIVE`, `_64`, `_GLOB_DAT`,
  `_JUMP_SLOT`. Imports bind to the kernel's export table (name → address):
  kbase's C runtime, the Rust primitives of section 3, and the exports of
  images loaded before (`i915.kmod` imports the DRM core from `drm.kmod`).
- **Build id.** Every image has a note `FreeTNU-kmod` with the build id of
  the kernel it was linked for (the hash the kernel build already makes of
  its sources, exported as `FREETNU_BUILD_ID`). A different id refuses the
  image: one log line, firmware framebuffer kept. So does any unresolved
  import, found while binding, before a single instruction of the image has
  run (no lazy binding).
- **Who may load.** The kernel itself, from `/lib/modules/freetnu/` only, at
  the point described below; and `kmodctl load NAME` for real root
  (`CAP_SYS_MODULE` in the initial user namespace), same directory. Never a
  path given by an unprivileged caller, never from another mount namespace's
  view. The file and every directory above it must be owned by root and not
  writable by group or others, or the image is refused.
- **Memory.** Text and read-only data are mapped read-only and executable or
  read-only; data and bss writable and never executable (NX); relocations
  are applied before the text is write-protected and `RELRO` is sealed after
  binding: W^X as in the kernel proper. Images live in their own window of
  the kernel half, within 2 GiB of the kernel so that `-mcmodel=small` code
  with PLT/GOT reaches the exports.
- **Unload.** Only on a failed attach (the driver's own detach has run and
  no thread, timeout or interrupt handler of it is left: kbase's
  `taskq_barrier`, `timeout_del_barrier`, `intr_barrier`), never for a
  driver in use.
- **Pairing with the kernel.** Kernel and images are one unit: `tools/mkota.py`
  puts `/boot/freetnu` and `/lib/modules/freetnu/*` in the same update
  step, so an update cannot leave a pair with different build ids, and if it
  somehow did, the rule above degrades to the firmware framebuffer instead
  of crashing. Installers copy, besides what they copy today:
  `/lib/modules/freetnu/` (whole directory) and the firmware directories of
  section 7 (`/lib/firmware/i915`, `amdgpu`, `radeon`).
- **When.** After the root file system is mounted (firmware lives there),
  from bootd's unit `gfx-drivers`, which runs `kmodctl gfx` and is ordered
  before `sddm`: the desktop never opens `card0` on the fallback device and
  then loses it. `kmodctl gfx` walks the PCI display controllers, boot
  display first, looks each up in `modules.pci`, and loads `drm.kmod` and the
  matching driver; with `gfx=safe` it does nothing.

Build time of all 1289 files on the development Mac: 25 s with 10 jobs. CI
builds the images in the desktop job only.

## 2. Layers

    Mesa (iris, radeonsi, r600, r300, crocus; anv, radv), KWin, libdrm          user
    ----------------------------------------------------------------------------------
    /dev/dri/card0, renderD128   open ioctl mmap poll read    dma-buf fd, sync_file fd
    /sys/class/drm, /sys/dev/char/226:*, /sys/bus/pci/devices/*                  Rust: drivers/drm/*
    ----------------------------------------------------------------------------------
    gfx entry points (C): drmopen/drmclose/drm_do_ioctl/drmread/drmkqfilter,
       udv_attach_drm + pgo_fault, dma-buf and sync_file fileops                 drm.kmod
    DRM core, GEM, TTM, scheduler, atomic KMS (OpenBSD's port, unchanged)        drm.kmod
    i915 | radeon | amdgpu | bochs (test)                                        *.kmod
    drm_linux.c: Linux API on OpenBSD API (unchanged)                            drm.kmod
    ----------------------------------------------------------------------------------
    OpenBSD kernel interface: 237 functions                                      kbase + gfx glue
    ----------------------------------------------------------------------------------
    FreeTNU kernel: threads and sleep, memory, PCI, interrupts, ACPI, VFS        Rust

`kernel/src/drivers/drm.rs` (the simpledrm-like device) stays as it is and
keeps owning `card0` until a driver has attached: section 6.

## 3. The OpenBSD interfaces DRM needs

All 237, by owner. "kbase" is the base layer built in parallel
(kernel/compat/bsd); "gfx" is this work (kernel/compat/drm), in C against the
real headers unless marked Rust.

**kbase has it**

- libkern and console: `memcpy memmove memset memcmp strlen strnlen strcmp
  strncmp strchr strrchr strnstr strlcpy strlcat ffs fls flsl snprintf
  vsnprintf printf vprintf panic panicstr __assert db_active arc4random
  arc4random_buf arc4random_uniform`
- memory: `malloc mallocarray free pool_init pool_destroy pool_get pool_put
  km_alloc km_free kv_any kv_page kp_none kp_zero kp_dirty kd_waitok
  kd_nowait dma_constraint no_constraint copyin copyout extent_alloc_subregion
  extent_free`
- locks: `__mtx_init mtx_enter mtx_enter_try mtx_leave _rw_init_flags
  rw_enter rw_exit rw_enter_read rw_exit_read rw_enter_write rw_exit_write
  rw_status _kernel_lock _kernel_unlock _kernel_lock_held splraise spllower
  splassert_ctl splassert_fail netlock sched_lock`
- sleep and threads: `tsleep tsleep_nsec msleep msleep_nsec sleep_setup
  sleep_finish unsleep wakeup wakeup_n wakeup_proc nowake yield assertwaitok
  kthread_create kthread_exit`
- deferred work and time: `timeout_set timeout_add timeout_add_msec
  timeout_add_nsec timeout_abs_ts timeout_del timeout_del_barrier task_set
  task_add task_del taskq_create taskq_destroy taskq_barrier systq hz tick
  jiffies nanotime nanouptime microuptime getnanotime gettime delay_func`
- autoconf: `config_found_sm config_detach config_activate_children
  config_suspend config_mountroot cold cdevsw suser reboot`
- PCI and bus: `pci_conf_read pci_conf_write pci_make_tag pci_decompose_tag
  pci_get_capability pci_find_device pci_probe_device pci_enumerate_bus
  pci_mapreg_type pci_mapreg_info pci_mapreg_map pci_intr_map
  pci_intr_map_msi pci_intr_string pci_intr_establish pci_intr_disestablish
  intr_barrier bus_space_map bus_space_unmap`; the `bus_dma` tag in
  `pa->pa_dmat` with working `_dmamem_alloc/_dmamem_map/_dmamap_load*`
  (called through the tag, so not in the symbol list)
- CPU: `cpu_vendor cpu_ecxfeature cpuspeed fpu_kernel_enter fpu_kernel_exit
  wbinvd_on_all_cpus atdevbase`
- firmware: `loadfirmware` (reads `/etc/firmware/NAME` on OpenBSD; here
  `/lib/firmware/NAME`, from process context, through `fs::vfs::read_file`)

**gfx adds**

| group | symbols | on top of |
|---|---|---|
| uvm objects and pages (`uvm_drm.c`) | `uao_create uao_detach uao_reference uvm_obj_init uvm_obj_destroy uvm_obj_wire uvm_obj_unwire uvm_pglistalloc uvm_pglistfree uvm_pagecopy uvm_atopg PHYS_TO_VM_PAGE uvm_page_physload uvm_wait uvmexp physmem kernel_map uvm_map uvmfault_unlockall vfs_stall_barrier` | `mm::pmm` (frames, contiguous and below-4 GiB allocation), a pfn → `struct vm_page` table filled on demand (a `vm_page` for every frame of RAM would cost about 110 bytes per page) |
| pmap for device mappings (`pmap_drm.c` + Rust `mm::devmap`) | `pmap_enter pmap_remove pmap_extract pmap_kenter_pa pmap_kremove pmap_page_remove pmap_zero_page kernel_pmap_store pmap_direct_base mem_range_attr_set` | `mm::paging` with a new backing `Backing::Dev` (section 4), the write-combining PAT entry (`paging::wc_bits`, exists), a reverse map frame → mappings for the frames drivers map into programs |
| file descriptors (`fd_drm.c` + Rust `fs::devfile`) | `fnew fdalloc fdinsert fdremove fdexpand fd_getfile fdrop` | a `FileKind::Dev` open file whose read/poll/ioctl/mmap/close call the `struct fileops` of an OpenBSD `struct file` (dma-buf, sync_file) |
| poll (`fd_drm.c`) | `selwakeup knote_locked` | waking tasks blocked in poll/epoll on the file |
| ACPI (`acpi_drm.c` + Rust) | `acpi_softc aml_searchname aml_evalnode aml_freevalue aml_nodename hw_vendor hw_prod hw_ver hw_power` | `drivers::aml` (`eval`, `exists`), SMBIOS strings |
| I²C (`i2c_exec.c`, `i2c_bitbang.c` from OpenBSD's `dev/i2c`, unchanged) | `iic_exec i2c_bitbang_initiate_xfer i2c_bitbang_send_start i2c_bitbang_send_stop i2c_bitbang_read_byte i2c_bitbang_write_byte` | nothing: pure code |
| console (`wscons_drm.c`) | `rasops_init rasops_alloc_screen rasops_free_screen rasops_show_screen rasops_claim_framebuffer rasops_cmap rasops_getchar rasops_list_font rasops_load_font rasops_scrollback wsdisplay_cnattach wsemuldisplaydevprint wsemuldisplaydevsubmatch ws_get_param ws_set_param vga_console_attached vga_is_console efifb_stolen` | `drivers::console` (section 6): `rasops_init` is where the driver hands FreeTNU the new framebuffer |
| AGP (`agp_drm.c`) | `agp_find_device agp_acquire agp_release agp_enable agp_get_info intagp_cd` | stubs that find nothing: only the pre-2004 legacy paths and Gen2-4 `intagp` use them. Intel Gen5 and later does not |
| DRM's own device node (`drm_freetnu.c`) | `drm_cd`, the `drm` `cfattach`, device numbers 226:N | kbase's autoconf |

Nine `amdgpu_atombios_*` symbols belong to the SI power files that OpenBSD
does not build either.

What the drivers need that is not a symbol: `curproc` and `curcpu()` (forked
`machine/cpu.h`), interrupt handlers at `IPL_TTY` that may `wakeup()` and
`task_add()`, kernel threads that sleep (workqueues are taskq threads,
`kthread_run` is `kthread_create`), `tsleep` in system calls (ioctls wait for
vblank, fences, locks). All of this is kbase's first deliverable; nothing of
DRM can run before it.

## 4. Memory: GEM objects in programs

OpenBSD's port maps a GEM or TTM object into a program as a `uvm_object`
whose pager has `pgo_fault`: the handler looks at the faulting address,
decides where the page is now (system memory, the GTT aperture, VRAM), enters
it with `pmap_enter(pmap, va, pa | PMAP_WC, prot, flags)` and returns; to move
an object it revokes the mappings (`pmap_page_protect`/`pmap_remove` through
the pages) and the next access faults again.

FreeTNU's `mm::paging` gets one new backing for this:

    Backing::Dev { obj: Arc<dyn DevPager>, offset: u64 }

    trait DevPager {
        fn fault(&self, sp: &AddressSpace, vma: &Vma, addr: u64, write: bool) -> Fault;  // Done | Retry | Bus | Oom
        fn open(&self) {}  fn close(&self) {}      // a mapping was copied (fork, split) or removed
    }

`AddressSpace::fault` calls `fault` with no lock of its own held; the pager
installs pages with `devmap::enter(sp, va, pa, prot, cache)` (cache: WB, WC or
UC through the PAT), which records (address space, va) under the frame in a
reverse map, and `devmap::revoke(pa)` / `revoke_range(sp, start, end)` remove
them again with a TLB shootdown. Frames entered this way carry `NOFREE`: the
object owns them, the address space never frees them; `fork` shares them
(they are `MAP_SHARED` by nature), `munmap` and exit drop the reverse-map
entries and call `close`. The C side wraps a `uvm_object` as a `DevPager`:
`udv_attach_drm(dev, prot, offset, size)` at `mmap`, `pgo_fault` with a
`struct uvm_faultinfo` built on the stack, `pgo_reference/pgo_detach` for
`open/close`. `sys_mmap` on a DRM file or a dma-buf goes there.

Write-combining: `PMAP_WC` and `PMAP_NOCACHE` in the physical-address
argument select the PAT entry (`paging::wc_bits()`); kernel mappings of the
aperture and of VRAM (`bus_space_map(..., BUS_SPACE_MAP_PREFETCHABLE)`,
`pmap_kenter_pa` from `vmap`/`ioremap_wc`) use the same.

The existing dumb-buffer path of `drivers/drm.rs` (`Backing::Shm`) is not
touched.

## 5. The user interface

Userspace is Alpine's, built for Linux: the structures are the same (OpenBSD
keeps `include/uapi/drm`), three things differ and are translated at the
door, in Rust (`drivers/drm/entry.rs`), not in the vendored code:

- **ioctl numbers.** Linux `_IOW` is bit 30 and `_IOR` bit 31; BSD `IOC_OUT`
  is bit 30 and `IOC_IN` bit 31: the two direction bits are swapped, size
  and number fields agree. BSD system calls hand drivers a kernel copy of
  the argument: the entry copies in for Linux-`_IOW`, calls
  `drm_do_ioctl(dev, minor, cmd, buf)`, copies out for Linux-`_IOR`.
  Pointers inside the structures are user pointers on both systems
  (`copyin/copyout` in the core).
- **one open, one file.** OpenBSD's `drmopen` uses a cloning device: each
  open gets its own minor, and the minor finds the `drm_file`. The entry
  allocates the clone minor per open file description and passes it; fork
  and dup share it, as they share the Linux `struct file`.
- **errno values** above 34 differ (`EAGAIN` 35 vs 11, `ETIMEDOUT` 60 vs
  110, `ENOSYS` 78 vs 38 ...): one table, applied to every result that
  leaves the C side. `ERESTARTSYS`/`ERESTART` become a restart of the system
  call, which FreeTNU does natively.

Nodes: `/dev/dri/card0` (226:0, group video) and `/dev/dri/renderD128`
(226:128, group render, mode 0666 as on Alpine with seatd), with
`/dev/dri/by-path/pci-0000:BB:DD.F-card` and `-render`. `read` returns
vblank and page-flip events, `poll` readiness comes from `selwakeup`.
PRIME file descriptors and sync files are `FileKind::Dev` files: `fstat`
says anonymous inode, `lseek(SEEK_END)` gives the dma-buf size (Mesa asks),
`mmap` works on dma-bufs, `poll` on both, and they pass over Unix sockets
like any other open file (Wayland's linux-dmabuf).

sysfs, as libdrm's `drmGetDevices2`, Mesa's loader and libudev-zero read it
(the desktop has no udev; KWin lists `/dev/dri` and asks libdrm):

    /sys/dev/char/226:0 -> ../../devices/pci0000:00/0000:00:02.0/drm/card0
    /sys/dev/char/226:128 -> .../drm/renderD128
    /sys/devices/pci0000:00/0000:00:02.0/{vendor,device,subsystem_vendor,subsystem_device,revision,class,config,uevent,boot_vga,resource}
        uevent: DRIVER=i915  PCI_ID=8086:9A49  PCI_SLOT_NAME=0000:00:02.0 ...
        subsystem -> ../../../bus/pci        driver -> ../../../bus/pci/drivers/i915
    .../drm/card0/{dev,uevent,device,subsystem}  card0-eDP-1/{status,enabled,edid,modes,dpms}
    /sys/class/drm/{card0,renderD128,card0-eDP-1,version}
    /sys/bus/pci/devices/0000:00:02.0 -> ../../../devices/pci0000:00/0000:00:02.0

The PCI part is written for every PCI device at boot (it does not need a
driver; `drmGetDevices2` and `lspci`-like tools use it), the `drm/` part when
a driver registers its minors and connectors (`drm_sysfs_*` are no-ops in
OpenBSD's port: the entry layer walks the connector list after
`drm_dev_register` and on hotplug events).

## 6. Fallback rules and the console

1. The firmware framebuffer and `drivers/drm.rs` on it are set up at boot,
   before any driver, exactly as today. Everything works from there.
2. `gfx=safe` (also accepted: `nomodeset`) on the kernel command line: no
   driver image is loaded. The boot menu has an entry "safe graphics" on
   every ISO and on installed systems. `gfx=i915|radeon|amdgpu|bochs` forces
   one driver, `gfx.debug=N` sets `drm.debug`.
3. Images are loaded as section 1 says: after the root is mounted, before
   the display manager, for the GPU that drives the boot display first. On an
   Optimus laptop the NVIDIA GPU is left to `gpu.rs`, which powers it down.
4. Attach is all or nothing. OpenBSD's drivers attach in two steps:
   `*_attach` maps registers and the interrupt, the `config_mountroot` hook
   runs the Linux probe and modesets. If either fails (`inteldrm_fatal_error`
   and friends), the driver calls its own `forcedetach`; the image is
   unloaded, `card0` stays the simpledrm device, and the log says why.
5. Takeover happens in one place: the driver's fbdev emulation has set a mode
   and calls `rasops_init(ri, ...)` with the new linear framebuffer. Our
   `rasops_init` gives it to `drivers::console` (`adopt_framebuffer`: new
   address, geometry, stride; the text grid is redrawn) and to `fbdev`, and
   moves `/dev/dri/card0` from the simpledrm device to the driver. From then
   on a compositor that opens `card0` talks to the real driver.
6. Text console afterwards: the driver's fbdev client keeps a framebuffer for
   the kernel console; when the DRM master goes away (compositor exit, VT
   switch) `drm_client_dev_restore`, which the core already calls from
   `drm_lastclose`, shows it again.
7. Panic: `bsod::show` draws through `console`'s framebuffer. If a
   compositor owns the screen it first asks the driver to show the fbdev
   framebuffer without sleeping (the `enter_ddb` hook OpenBSD's drivers
   implement); if that is not possible the panic text still goes to the
   serial port and to the persistent log (`fs::persist`).
8. Shutdown and reboot: `config_suspend(DVACT_POWERDOWN)`; the firmware
   framebuffer is not restored (nothing reads the screen after that).

## 7. Renderer selection, packages, firmware

`invidio` already decides the renderer: `/proc/driver/gpu` lists the
kernel's drivers (`drivers: simpledrm i915`) and each GPU's `driver=`;
`invidio boot` writes `/run/invidio/env.sh`, which the Plasma session reads
(`/etc/xdg/plasma-workspace/env/10-freetnu-graphics.sh`). Change: the
registry entries `i915`, `amdgpu`, `radeon` name the kernel driver; when the
kernel reports it bound to the boot display the environment is empty (KWin
composites with OpenGL through GBM/EGL, Mesa picks iris/radeonsi by PCI id),
otherwise it is today's software set (`KWIN_COMPOSE=O2
LIBGL_ALWAYS_SOFTWARE=1 QT_QUICK_BACKEND=software`). Overrides: `invidio use
software`, and `gfx=safe` (no driver bound, so software). A driver that is
bound but whose Mesa driver is not installed also selects software.

Packages (Alpine v3.21 names; `universev2/packages.list` has only
`mesa-dri-gallium mesa-gbm mesa-egl mesa-utils mesa-vulkan-swrast` today):
`mesa-vulkan-intel`, `mesa-vulkan-ati`, `mesa-va-gallium`,
`intel-media-driver`, `libva`, `linux-firmware-i915`, `linux-firmware-amdgpu`,
`linux-firmware-radeon`, later `linux-firmware-nvidia`. `mesa-dri-gallium`
already contains iris, crocus, radeonsi, r600, r300 and nouveau.

Firmware: i915 asks for `i915/tgl_dmc_ver2_12.bin` (display power states),
`i915/tgl_guc_70.bin` and `i915/tgl_huc.bin` on Tiger Lake; without DMC the
display works with less power saving, without GuC the driver uses execlists.
amdgpu cannot start without its microcode (`amdgpu/*.bin`), radeon needs
`radeon/*.bin` for R600 and later. OpenBSD names some files differently
(`/etc/firmware/i915/...` is the same tree); `loadfirmware` maps the name
onto `/lib/firmware`.

## 8. Reports from machines we cannot see

`invidio report --file [PATH]` writes one text file: kernel version and
command line, `/proc/driver/gpu`, every PCI display controller with ids and
BARs, the kernel log lines of `drm`, the driver, `kmod:` and `firmware:`,
connector states and EDIDs (hex) from `/sys/class/drm`, the session's
environment and the renderer string (`eglinfo`/`glxinfo -B` if installed).
Without a path it writes `/var/log/invidio-report-DATE.txt` and, when the
boot medium's FAT partition is found, a copy there (`FREETNU-REPORT.TXT`),
so a machine with a black screen under the real driver can be booted with
"safe graphics" and the previous boot's log (kept by `fs::persist`) carried
away on the stick.

## 9. Tests

No GPU of the three families exists here (QEMU under TCG on an ARM Mac). What can be shown, and how:

| what | how | proves |
|---|---|---|
| `Backing::Dev`, write-combining, revoke | kernel self-test device `/dev/gfxtest` + a test program in QEMU | section 4, without C |
| dma-buf-like and sync_file-like descriptors | same device, plus passing over a Unix socket | section 5, the Rust half |
| sysfs layout | `drmdevice` from libdrm-tests | section 5 |
| safe graphics, forced driver, missing or mismatched image | boot with `gfx=safe`, `gfx=i915` on a machine without the GPU, an image with a wrong build id | sections 1 and 6 |
| DRM core, atomic KMS, GEM, PRIME, vblank, mode changes | `bochs.kmod`: a small KMS driver written here for QEMU's `bochs-display`/`VGA` (DISPI registers), on the unchanged core; `modetest`, weston, KWin + Plasma on it | everything above the drivers, and the loader |
| a real driver's attach path | `radeon.kmod` on QEMU's `-device ati-vga,model=rv100` (PCI 1002:5159, an R100): to be tried; QEMU emulates little of the chip | TTM, I²C, interrupts of one real driver, as far as it gets |
| virtio-gpu | everything, also with real OpenGL: section 15 | that driver, the DRM core, Mesa and KWin on it |
| i915, amdgpu | nothing until the owner boots the laptop | "builds, links, attaches by PCI id in code" |

## 10. NVIDIA

NVIDIA's open kernel modules (MIT) consist of a large part that knows nothing
of an operating system (`src/nvidia`, the resource manager; `src/nvidia-modeset`,
displays) and a thin one for Linux. FreeTNU uses the first unchanged and has
its own instead of the second.

- Repository `tnuproject/freetnu-nvidia`, submodule `kernel/compat/nvidia`.
  `tools/mknvidia.py` builds `nvidia.kmod` (13 MiB) and `nvidia-modeset.kmod`.
  FreeTNU's side is `freetnu/{prim,os,nv,reg,modeset,closed}.c` there and
  `kernel/src/compat/nvidia.rs`: `/dev/nvidiactl`, `/dev/nvidiaN`,
  `/dev/nvidia-modeset`, `/proc/driver/nvidia`.
- Turing and later (GTX 16, RTX 20 on): the driver talks to NVIDIA's firmware
  on the GPU's own processor (GSP). Older cards have no driver.
- The kernel loads the images for any NVIDIA GPU, also the one that is not the
  display's (Optimus), but only if `/lib/firmware/nvidia/<version>` exists: the
  package `nvidia-firmware`. Without it the GPU can be powered down as before.
  `nvidia=off` on the kernel command line, or safe graphics, leaves it alone.
- `nvidia-driver` has NVIDIA's Vulkan, OpenGL and EGL libraries, unchanged, in
  the tree of `glibc-runtime`: programs for glibc use them (`glibc-run`, Steam).
- A driver that fails while it starts is given up without the other GPU's.
- A GPU that does not start says why in `/proc/driver/nvidia/gpus/*/failure`,
  in `/proc/driver/gpu` and through `invidio`. The start is tried twice, with a
  function-level reset in between: a GPU that the system before this one left
  half started refuses a second start until then.

**NVIDIA's binary resource manager** (`nv-kernel.o_binary` of the driver for
Linux) can take the place of the one built from source. It is not part of
FreeTNU: the package `nvidia-kernel-closed` has the file as NVIDIA published it,
which its licence allows, and the kernel binds it to `nvidia-closed.kmod`,
FreeTNU's side compiled for it, in memory (`load_object` in
`kernel/src/kmod.rs`). It is a relocatable object for a kernel in the last
2 GiB of the address space, so the two are mapped there, above the kernel. What
differs from the open one: calls into it bring a stack of their own, calls
through registers go through thunks, and it can run a GPU without the GSP
firmware, which is what the second attempt does. `nvidia=open` on the command
line leaves it out; `invidio setup --driver nvidia` and `nvidia-open` change
between them.

**Power** (`kernel/src/drivers/pcipower.rs`). An Optimus laptop switches the
GPU's supply through ACPI: `_PR0`/`_PR3` of the PCI Express port above it name
the power resource. Waking a GPU therefore goes from the root down: the port's
supply, the port out of D3hot, the link, then the GPU's own supply, `_PS0`, D0,
and its configuration registers, which are remembered at boot, before anything
was switched off. Every step is checked, and what fails is named. The supply is
taken away (`D3cold`) where the firmware has a switch for it (`_PR3`); if a GPU
does not come back from that, the switch is turned once more and D3cold is not
used again. `d3cold_allowed` in the GPU's sysfs directory says 1 or 0 for good,
`d3cold=off` on the command line too.

A discrete GPU that no driver has taken is switched off two seconds after the
start (`gpu.rest=off`: it stays on), NVIDIA's driver puts one to sleep that
nobody has used for ten seconds, and both are off while the computer sleeps. The
integrated GPU goes to D3hot for s2idle after its driver has let go of it: the
platform does not go below C10 otherwise.

The registers above 0x100 (PCI Express) are read through memory, at the address
in ACPI's MCFG table. Without them the resource manager took all-ones for the
description of the GPU's virtual functions and gave that to the firmware.

Tested in QEMU with a device that has the PCI identity, the chip id and the
supply of a laptop RTX 3050 (`tests/qemu/devices/dev-testgpu.c` with the ACPI
table of `tests/qemu/ssdt-gpu.py`; `tests/progs/nvtest.c`): both drivers load,
wake the GPU out of D3hot and D3cold, name it, answer their clients, read the
firmware, and stop at the card's BIOS, which the device does not have; the
failure is reported and the system goes on. On a real laptop the open driver of
0.5.5 loaded and the GPU did not start (an I/O error); what is described here
under power, reset and registers is the answer to that. **Not tested: a real GPU
that starts.**

Missing: `nvidia-drm` (a render node and shared buffers, which a program needs
to show in a window of the other GPU's desktop what the NVIDIA GPU drew), power
saving while a program has the GPU open, `nvidia-uvm` (CUDA).

## 11. Order of work

1. This document.
2. Rust pieces without C: `Backing::Dev` + `devmap`, `FileKind::Dev`
   anonymous files with a self-test device, PCI sysfs, `gfx=` option and boot
   entry, `invidio report --file`, renderer selection.
3. `tools/drm_sync.py`, the copied tree, standalone build of all four
   parts (`tools/drm_sync.py build`), the gfx glue of section 3 in C.
4. With kbase merged: loader, `drm.kmod` + `bochs.kmod` in QEMU up to Plasma,
   then the three drivers as images; firmware packages; Mesa selection.
5. User documents, PCI id coverage, ROADMAP entries for what was verified.

## 12. Drivers that OpenBSD does not have: xe

`xe` is Intel's driver for Lunar Lake, Battlemage and what comes after them. It
is MIT, and it is written for the DRM of the same Linux version (6.18) that
OpenBSD's code follows, so it runs on the core that is already there.

- The files are in `kernel/compat/bsd/fromlinux/xe`. `tools/linux_sync.py` makes
  them from Linux's: it changes the names that OpenBSD changes too (`mutex` to
  `rwlock`, `page` to `vm_page`, the opposite meaning of `PAGE_MASK`). Changes of
  FreeTNU are inside `#ifdef __FreeTNU__`. `linux_sync.py check` proves both.
- Files that are not MIT are never copied. What the driver needs of them is
  written again, from how it is used; `fromlinux/SYNC` marks them `own`.
- `freetnu/drm/linux_drm.c` is what such a driver finds instead of Linux: PCI,
  interrupts, the console, opening and closing. `fromlinux/xe.build` says what
  goes into `xe.kmod`.
- `xe` is the default from Lunar Lake on and for the cards (DG1, Arc), `i915` before.
  `gfx=xe` on the kernel command line forces it for the older ones it knows
  (Tiger Lake and later). `drm.debug=0x1e` makes the drivers say what they do.
- Firmware: the package `xe-firmware`.

Without: memory of the program used as a buffer (userptr), buffers imported from
another GPU, observation counters, encrypted content (GSC proxy, PXP), a dump of
the card's state after a hang, resizing of the memory window.

Tested in QEMU on a simulated card (`tests/qemu/devices/dev-testxe.c`) as Lunar
Lake, Battlemage, Panther Lake and Tiger Lake: start, firmware loading, memory,
all engines, fences, recovery from a hang. **Not tested: a real card, and any
picture on a real screen.**

## 13. nouveau

The community's driver for NVIDIA's cards, from Linux like `xe`, in
`kernel/compat/bsd/fromlinux/nouveau`.

- Linux's files with the MIT licence, and 53 headers written anew from how the
  files use them, because Linux's name no licence. An error in one of them is an
  error that Linux does not have: look there first.
- `freetnu/drm/nouveau_entry.c` is the glue. Left out: AGP, Tegra, TV encoders on
  I2C, sensors in `/sys`, shared virtual memory, PRIME import.
- Chips from Ampere (GA10x) on are driven only through NVIDIA's firmware on the
  card (GSP).
- The kernel uses it for the chip that drives the screen when the package
  `nouveau-firmware` is installed and NVIDIA's own driver is not, or with
  `gfx=nouveau`. It is not the default because no real card has run it.
- In a laptop with two chips it does not take the second one: there is one DRM
  card at a time.

Tested in QEMU on a simulated Kepler card (`tests/qemu/devices/dev-testnv.c`).
The firmware path of Turing and later is not tested at all.

## 14. Waiting in a driver

The kernel runs with interrupts off. `DELAY()` therefore keeps out what the driver
waits for when that comes from an interrupt or from another thread. OpenBSD's DRM
turns `usleep_range()` into `DELAY()`; here it is `freetnu_usleep()`, which waits
on the spot for the first 0.3 ms and then sleeps, 1 ms at a time.

A driver that meets a fatal error while it attaches is not taken down again: it
stays as it is, its interrupts and its access to memory are switched off, and the
display stays with the firmware's framebuffer.

A sleep that a signal may end is refused at once while a signal waits, also the
one that ends the task. Linux's code asks `signal_pending_state()` in the same
loop, so that must give the same answer: `SIGPENDING()` asks the kernel
(`freetnu_sigpending()`), which keeps the signals; `struct proc` does not have
them. If the two disagree, the loop never sleeps and never ends, and the kernel
lock stays taken: up to 0.5.7 a program that was killed while it waited for the
GPU stopped the machine.

`kernel/src/lockup.rs` is there for the next mistake of this kind. A processor
that has waited 8 seconds for one and the same holder of the lock sends it an
NMI, and the holder's place and callers go to the log (`tools/ksymbolize.py`
names them). When it is in a driver image on behalf of a program, that program's
task is led out of the driver after 12 seconds and exits (a kernel thread after
30). What the driver had begun stays half done. Work of the kernel itself is only
reported.

`tests/progs/i915test.c` has both cases (`busy`, `hang`): programs killed while
the engine works for them, work of others beside a batch that does not end, and a
batch that only a reset ends.

## 15. virtio-gpu: virtual machines

`virtio_gpu.kmod` is Linux's driver (MIT) on the same core, in
`kernel/compat/bsd/fromlinux/virtio`. It gives virtual machines a hardware pointer,
resizing with the window, and with a host that has it the host's 3D.

- What the files need and Linux has only under the GPL is ours, written from the
  virtio specification: `freetnu/drm/virtio_core.c` (rings, interrupts, the window
  to the host's memory), `virtio_gpu_mem.c` (buffers), `virtio_gpu_entry.c` (start,
  console, sleep, a host that fails).
- The Rust driver (`kernel/src/drivers/virtio/gpu.rs`) has the display first, before
  there is a file system, and keeps it with `gfx=safe`. The image takes the device
  over from it, draws the console's picture on, and leaves the device to it again for
  the blue screen, or when the image crashes.
- The render node `/dev/dri/renderD128` exists only when the host has 3D *and* says
  what it can do. Without it `invidio` picks software rendering and says why.
- The host is not trusted, nor is a program: lengths, numbers and answers of the
  host are checked, and nothing waits for it without an end.
- Buffers get at most three quarters of the memory, all programs together. One
  program may have twice what it leaves for the others: half of the memory when it is
  alone, less when others have some, and there is always something for the next. It
  counts who asks, not through which open file or who opened the card. The window to
  the host's memory is shared out in the same way, and so are the places in the queue
  to the host: work that ends with a fence may take as long as it likes, so it gets
  three quarters of them. A program that has too much under way waits for its own.
- A host that is silent for 60 s (`virtio_gpu.wait=N` seconds) gets a new start:
  pictures in our memory are shown again, contexts with 3D are lost and their
  programs are told. Long work is no silence: before that the host is asked something
  that needs no work, and only if this gets no answer either it is dead.
- After five new starts in ten minutes the display stops until the machine starts
  again: the device is reset, there are no new buffers, and closed ones give their
  memory back. (If the device does not even say that it was reset, it may still write
  to that memory; then the kernel keeps it.)
- Suspend to idle keeps everything. Suspend to RAM works in 2D and is refused with
  3D: what the host has in its memory would be gone. The kernel log says so.
- `virgl=0` on the kernel command line leaves the host's 3D alone.

Left out: buffers imported from another card.

Tested in QEMU 11 with `virtio-vga`, `virtio-gpu-pci`, a simulated host, and real
virglrenderer (`virtio-vga-gl`, `blob=on,hostmem=256M`, `venus=on`) with Mesa 24.2 and
26.3 and KWin. **Not tested: a host with a real graphics card, crosvm,
cloud-hypervisor, UTM on a Mac.**
