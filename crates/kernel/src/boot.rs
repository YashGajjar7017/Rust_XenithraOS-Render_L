//! Limine Boot Protocol v8 Raw Request & Response Structures.

use core::ptr::NonNull;

#[used]
#[link_section = ".limine_requests_start"]
static LIMINE_REQUESTS_START: [u64; 4] = [
    0xf6b8f4b39de7d1ae,
    0xfab91a6940fcb9cf,
    0x785c6ed015d3e316,
    0x181e920a7852b9d9,
];

#[used]
#[link_section = ".limine_requests"]
static LIMINE_BASE_REVISION: [u64; 3] = [0xf9562b2d5c95a6c8, 0x6a7b384944536bdc, 2];

#[used]
#[link_section = ".limine_requests_end"]
static LIMINE_REQUESTS_END: [u64; 2] = [0xadc0e0531bb10d03, 0x9572709f31764c62];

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
}

#[repr(C)]
pub struct FramebufferResponse {
    pub revision: u64,
    pub framebuffer_count: u64,
    pub framebuffers: *const *const Framebuffer,
}

#[repr(C)]
pub struct FramebufferRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const FramebufferResponse,
}

unsafe impl Sync for FramebufferRequest {}

#[used]
#[link_section = ".limine_requests"]
pub static FRAMEBUFFER_REQUEST: FramebufferRequest = FramebufferRequest {
    id: [
        0xc7b1dd30df4c8b88,
        0x0a82e883a194f07b,
        0x9d5827dcd881dd75,
        0xa3148604f6fab11b,
    ],
    revision: 0,
    response: core::ptr::null(),
};

#[repr(C)]
pub struct HhdmResponse {
    pub revision: u64,
    pub offset: u64,
}

#[repr(C)]
pub struct HhdmRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const HhdmResponse,
}

unsafe impl Sync for HhdmRequest {}

#[used]
#[link_section = ".limine_requests"]
pub static HHDM_REQUEST: HhdmRequest = HhdmRequest {
    id: [
        0xc7b1dd30df4c8b88,
        0x0a82e883a194f07b,
        0x48dcf1cb8ad2b852,
        0x63984e959a98244b,
    ],
    revision: 0,
    response: core::ptr::null(),
};

pub const MEMMAP_USABLE: u64 = 0;

#[repr(C)]
pub struct MemmapEntry {
    pub base: u64,
    pub length: u64,
    pub kind: u64,
}

#[repr(C)]
pub struct MemmapResponse {
    pub revision: u64,
    pub entry_count: u64,
    pub entries: *const *const MemmapEntry,
}

#[repr(C)]
pub struct MemmapRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const MemmapResponse,
}

unsafe impl Sync for MemmapRequest {}

#[used]
#[link_section = ".limine_requests"]
pub static MEMMAP_REQUEST: MemmapRequest = MemmapRequest {
    id: [
        0xc7b1dd30df4c8b88,
        0x0a82e883a194f07b,
        0x67cf3d9d378a806f,
        0xe304acdfc50c3c62,
    ],
    revision: 0,
    response: core::ptr::null(),
};

pub fn hhdm_offset() -> u64 {
    // SAFETY: Limine populates `HHDM_REQUEST.response` before `_start`; volatile read prevents
    // LLVM from constant-folding the initial null pointer.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(HHDM_REQUEST.response));
        NonNull::new(resp_ptr as *mut HhdmResponse)
            .map(|r| r.as_ref().offset)
            .unwrap_or(0xffff_8000_0000_0000)
    }
}

pub fn framebuffer_info() -> Option<&'static Framebuffer> {
    // SAFETY: Volatile read prevents LLVM from constant-folding `FRAMEBUFFER_REQUEST.response`.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(FRAMEBUFFER_REQUEST.response));
        let resp = NonNull::new(resp_ptr as *mut FramebufferResponse)?.as_ref();
        if resp.framebuffer_count == 0 || resp.framebuffers.is_null() {
            return None;
        }
        let fb_ptr = core::ptr::read_volatile(resp.framebuffers);
        NonNull::new(fb_ptr as *mut Framebuffer).map(|p| p.as_ref())
    }
}

#[repr(C)]
pub struct LimineFile {
    pub revision: u64,
    pub address: *mut u8,
    pub size: u64,
    pub path: *const u8,
    pub string: *const u8,
}

#[repr(C)]
pub struct ModuleResponse {
    pub revision: u64,
    pub module_count: u64,
    pub modules: *const *const LimineFile,
}

#[repr(C)]
pub struct ModuleRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const ModuleResponse,
    pub internal_module_count: u64,
    pub internal_modules: *const u64,
}

unsafe impl Sync for ModuleRequest {}

#[used]
#[link_section = ".limine_requests"]
pub static MODULE_REQUEST: ModuleRequest = ModuleRequest {
    id: [
        0xc7b1dd30df4c8b88,
        0x0a82e883a194f07b,
        0x3e7e279702be32af,
        0xca1c4f3bd1280cee,
    ],
    revision: 0,
    response: core::ptr::null(),
    internal_module_count: 0,
    internal_modules: core::ptr::null(),
};

pub fn ui_module_info() -> Option<(u64, u64)> {
    // SAFETY: Volatile read prevents LLVM from constant-folding `MODULE_REQUEST.response`.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(MODULE_REQUEST.response));
        let resp = NonNull::new(resp_ptr as *mut ModuleResponse)?.as_ref();
        if resp.module_count == 0 || resp.modules.is_null() {
            return None;
        }
        let file_ptr = core::ptr::read_volatile(resp.modules);
        let file = NonNull::new(file_ptr as *mut LimineFile)?.as_ref();
        Some((file.address as u64, file.size))
    }
}

pub fn wallpaper_module_bytes() -> Option<&'static [u8]> {
    // SAFETY: Volatile read on Limine `MODULE_REQUEST` finds the 1280x800x4 nature wallpaper.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(MODULE_REQUEST.response));
        let resp = NonNull::new(resp_ptr as *mut ModuleResponse)?.as_ref();
        for i in 0..resp.module_count as usize {
            let file_ptr = core::ptr::read_volatile(resp.modules.add(i));
            if let Some(f) = NonNull::new(file_ptr as *mut LimineFile) {
                let file = f.as_ref();
                if file.size >= 1280 * 800 * 4 && !file.address.is_null() {
                    return Some(core::slice::from_raw_parts(file.address, file.size as usize));
                }
            }
        }
        None
    }
}

#[repr(C)]
pub struct ExecutableCmdlineResponse {
    pub revision: u64,
    pub cmdline: *const u8,
}

#[repr(C)]
pub struct ExecutableCmdlineRequest {
    pub id: [u64; 4],
    pub revision: u64,
    pub response: *const ExecutableCmdlineResponse,
}

unsafe impl Sync for ExecutableCmdlineRequest {}

#[used]
#[link_section = ".limine_requests"]
pub static CMDLINE_REQUEST: ExecutableCmdlineRequest = ExecutableCmdlineRequest {
    id: [
        0xc7b1dd30df4c8b88,
        0x0a82e883a194f07b,
        0x4b161536e598651e,
        0xb390ad4a2f1f303a,
    ],
    revision: 0,
    response: core::ptr::null(),
};

pub fn boot_cmdline() -> &'static str {
    // SAFETY: Volatile read prevents LLVM from constant-folding `CMDLINE_REQUEST.response`.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(CMDLINE_REQUEST.response));
        let Some(resp) = NonNull::new(resp_ptr as *mut ExecutableCmdlineResponse) else {
            return "mode=gui";
        };
        let cstr_ptr = resp.as_ref().cmdline;
        if cstr_ptr.is_null() {
            return "mode=gui";
        }
        let mut len = 0usize;
        while *cstr_ptr.add(len) != 0 && len < 256 {
            len += 1;
        }
        let slice = core::slice::from_raw_parts(cstr_ptr, len);
        core::str::from_utf8(slice).unwrap_or("mode=gui")
    }
}

pub fn memmap_response() -> Option<&'static MemmapResponse> {
    // SAFETY: Volatile read prevents LLVM from constant-folding `MEMMAP_REQUEST.response`.
    unsafe {
        let resp_ptr = core::ptr::read_volatile(core::ptr::addr_of!(MEMMAP_REQUEST.response));
        NonNull::new(resp_ptr as *mut MemmapResponse).map(|p| p.as_ref())
    }
}
