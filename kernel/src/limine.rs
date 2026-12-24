//! Minimal, self-contained implementation of the Limine boot protocol
//! (base revision 3). Only the requests FreeTNU needs are declared.

use core::cell::UnsafeCell;
use core::ptr;

const COMMON_MAGIC: [u64; 2] = [0xc7b1dd30df4c8b88, 0x0a82e883a194f07b];

#[repr(C)]
pub struct Request<R> {
    id: [u64; 4],
    revision: u64,
    response: UnsafeCell<*const R>,
}

unsafe impl<R> Sync for Request<R> {}

impl<R> Request<R> {
    pub const fn new(a: u64, b: u64) -> Self {
        Self {
            id: [COMMON_MAGIC[0], COMMON_MAGIC[1], a, b],
            revision: 0,
            response: UnsafeCell::new(ptr::null()),
        }
    }
    pub fn response(&self) -> Option<&'static R> {
        let p = unsafe { ptr::read_volatile(self.response.get()) };
        if p.is_null() { None } else { Some(unsafe { &*p }) }
    }
}

#[repr(C)]
pub struct ModuleRequest {
    inner: Request<ModuleResponse>,
    internal_module_count: u64,
    internal_modules: *const u8,
}
unsafe impl Sync for ModuleRequest {}
impl ModuleRequest {
    pub fn response(&self) -> Option<&'static ModuleResponse> { self.inner.response() }
}

#[repr(C)]
pub struct BaseRevision(UnsafeCell<[u64; 3]>);
unsafe impl Sync for BaseRevision {}
impl BaseRevision {
    pub fn supported(&self) -> bool {
        unsafe { ptr::read_volatile(&(*self.0.get())[2]) == 0 }
    }
}

#[repr(C)]
pub struct Marker<const N: usize>([u64; N]);

// ---------------------------------------------------------------- responses

#[repr(C)]
pub struct BootloaderInfoResponse {
    pub revision: u64,
    pub name: *const u8,
    pub version: *const u8,
}

#[repr(C)]
pub struct HhdmResponse {
    pub revision: u64,
    pub offset: u64,
}

#[repr(C)]
pub struct Framebuffer {
    pub address: *mut u8,
    pub width: u64,
    pub height: u64,
    pub pitch: u64,
    pub bpp: u16,
    pub memory_model: u8,
    pub red_mask_size: u8,
    pub red_mask_shift: u8,
    pub green_mask_size: u8,
    pub green_mask_shift: u8,
    pub blue_mask_size: u8,
    pub blue_mask_shift: u8,
    pub unused: [u8; 7],
    pub edid_size: u64,
    pub edid: *const u8,
}

#[repr(C)]
pub struct FramebufferResponse {
    pub revision: u64,
    pub count: u64,
    pub framebuffers: *const *const Framebuffer,
}

pub const MEMMAP_USABLE: u64 = 0;
pub const MEMMAP_RESERVED: u64 = 1;
pub const MEMMAP_ACPI_RECLAIMABLE: u64 = 2;
pub const MEMMAP_ACPI_NVS: u64 = 3;
pub const MEMMAP_BAD: u64 = 4;
pub const MEMMAP_BOOTLOADER_RECLAIMABLE: u64 = 5;
pub const MEMMAP_KERNEL_AND_MODULES: u64 = 6;
pub const MEMMAP_FRAMEBUFFER: u64 = 7;

#[repr(C)]
pub struct MemmapEntry {
    pub base: u64,
    pub length: u64,
    pub kind: u64,
}

#[repr(C)]
pub struct MemmapResponse {
    pub revision: u64,
    pub count: u64,
    pub entries: *const *const MemmapEntry,
}

impl MemmapResponse {
    pub fn entries(&self) -> impl Iterator<Item = &'static MemmapEntry> {
        let base = self.entries;
        (0..self.count as usize).map(move |i| unsafe { &**base.add(i) })
    }
}

#[repr(C)]
pub struct File {
    pub revision: u64,
    pub address: *const u8,
    pub size: u64,
    pub path: *const u8,
    pub string: *const u8,
    // remaining fields unused
}

#[repr(C)]
pub struct ModuleResponse {
    pub revision: u64,
    pub count: u64,
    pub modules: *const *const File,
}

impl ModuleResponse {
    pub fn modules(&self) -> impl Iterator<Item = &'static File> {
        let base = self.modules;
        (0..self.count as usize).map(move |i| unsafe { &**base.add(i) })
    }
}

#[repr(C)]
pub struct SmbiosResponse { pub revision: u64, pub entry_32: u64, pub entry_64: u64 }

#[repr(C)]
pub struct RsdpResponse {
    pub revision: u64,
    pub address: u64,
}

#[repr(C)]
pub struct ExecutableFileResponse {
    pub revision: u64,
    pub file: *const File,
}

#[repr(C)]
pub struct ExecutableAddressResponse {
    pub revision: u64,
    pub physical_base: u64,
    pub virtual_base: u64,
}

// ------------------------------------------------------------------ requests

#[used]
#[link_section = ".limine_requests_start"]
static START_MARKER: Marker<4> =
    Marker([0xf6b8f4b39de7d1ae, 0xfab91a6940fcb9cf, 0x785c6ed015d3e316, 0x181e920a7852b9d9]);

#[used]
#[link_section = ".limine_requests"]
pub static BASE_REVISION: BaseRevision =
    BaseRevision(UnsafeCell::new([0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 3]));

#[used]
#[link_section = ".limine_requests"]
pub static BOOTLOADER_INFO: Request<BootloaderInfoResponse> =
    Request::new(0xf55038d8e2a1202f, 0x279426fcf5f59740);

#[used]
#[link_section = ".limine_requests"]
pub static HHDM: Request<HhdmResponse> = Request::new(0x48dcf1cb8ad2b852, 0x63984e959a98244b);

#[used]
#[link_section = ".limine_requests"]
pub static FRAMEBUFFER: Request<FramebufferResponse> =
    Request::new(0x9d5827dcd881dd75, 0xa3148604f6fab11b);

#[used]
#[link_section = ".limine_requests"]
pub static MEMMAP: Request<MemmapResponse> = Request::new(0x67cf3d9d378a806f, 0xe304acdfc50c3c62);

#[used]
#[link_section = ".limine_requests"]
pub static MODULES: ModuleRequest = ModuleRequest {
    inner: Request::new(0x3e7e279702be32af, 0xca1c4f3bd1280cee),
    internal_module_count: 0,
    internal_modules: ptr::null(),
};

#[used]
#[link_section = ".limine_requests"]
pub static RSDP: Request<RsdpResponse> = Request::new(0xc5e77b6b397e7b43, 0x27637845accdcf3c);
#[used]
#[link_section = ".limine_requests"]
pub static SMBIOS: Request<SmbiosResponse> = Request::new(0x9e9046f11e095391, 0xaa4a520fefbde5ee);

#[used]
#[link_section = ".limine_requests"]
pub static EXECUTABLE_FILE: Request<ExecutableFileResponse> =
    Request::new(0xad97e90e83f1ed67, 0x31eb5d1c5ff23b69);

#[used]
#[link_section = ".limine_requests"]
pub static EXECUTABLE_ADDRESS: Request<ExecutableAddressResponse> =
    Request::new(0x71ba76863cc55f63, 0xb2644a48c516a487);

#[repr(C)]
pub struct CmdlineResponse {
    pub revision: u64,
    pub cmdline: *const u8,
}

#[used]
#[link_section = ".limine_requests"]
pub static CMDLINE: Request<CmdlineResponse> = Request::new(0x4b161536e598651e, 0xb390ad4a2f1f303a);

/// Read a NUL-terminated C string handed over by the bootloader.
pub fn cstr(p: *const u8) -> &'static str {
    if p.is_null() {
        return "";
    }
    unsafe {
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        core::str::from_utf8(core::slice::from_raw_parts(p, len)).unwrap_or("?")
    }
}

#[repr(C)]
pub struct EfiSystemTableResponse {
    pub revision: u64,
    /// Physical address of the EFI system table (UEFI boots only).
    pub address: u64,
}

#[used]
#[link_section = ".limine_requests"]
pub static EFI_SYSTEM_TABLE: Request<EfiSystemTableResponse> = Request::new(0x5ceba5163eaaf6d6, 0x0a6981610cf65fcc);

#[repr(C)]
pub struct MpRequest {
    inner: Request<crate::arch::smp::MpResponse>,
    flags: u64,
}
unsafe impl Sync for MpRequest {}
impl MpRequest {
    pub fn response(&self) -> Option<&'static crate::arch::smp::MpResponse> { self.inner.response() }
}

/// Multiprocessor request: Limine parks the APs until we hand them an entry point.
#[used]
#[link_section = ".limine_requests"]
pub static MP: MpRequest = MpRequest { inner: Request::new(0x95a67b819a1b857e, 0xa0b61b723b6a73e0), flags: 0 };

#[used]
#[link_section = ".limine_requests_end"]
static END_MARKER: Marker<2> = Marker([0xadc0e0531bb10d03, 0x9572709f31764c62]);
