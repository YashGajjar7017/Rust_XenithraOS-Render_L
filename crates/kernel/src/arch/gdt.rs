use core::arch::asm;
use core::mem::size_of;
use spin::Once;

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const USER_DS: u16 = 0x18 | 3;
pub const USER_CS: u16 = 0x20 | 3;
pub const TSS_SEL: u16 = 0x28;

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct TaskStateSegment {
    pub reserved1: u32,
    pub rsp: [u64; 3],
    pub reserved2: u64,
    pub ist: [u64; 7],
    pub reserved3: u64,
    pub reserved4: u16,
    pub iomap_base: u16,
}

impl TaskStateSegment {
    const fn new() -> Self {
        Self {
            reserved1: 0,
            rsp: [0; 3],
            reserved2: 0,
            ist: [0; 7],
            reserved3: 0,
            reserved4: 0,
            iomap_base: size_of::<TaskStateSegment>() as u16,
        }
    }
}

#[repr(C, packed)]
struct GdtDescriptor {
    limit: u16,
    base: u64,
}

#[repr(C, align(16))]
struct GdtTable {
    entries: [u64; 7],
}

static mut DOUBLE_FAULT_STACK: [u8; 4096 * 4] = [0; 4096 * 4];
static mut TSS: TaskStateSegment = TaskStateSegment::new();
static GDT: Once<GdtTable> = Once::new();

pub fn init() {
    // SAFETY: Single-core boot initialization before interrupts are enabled.
    let tss_addr = unsafe {
        let stack_top = core::ptr::addr_of!(DOUBLE_FAULT_STACK) as u64 + (4096 * 4) as u64;
        TSS.ist[0] = stack_top;
        TSS.rsp[0] = stack_top;
        core::ptr::addr_of!(TSS) as u64
    };

    let tss_limit = (size_of::<TaskStateSegment>() - 1) as u64;
    let tss_low = (tss_limit & 0xFFFF)
        | ((tss_addr & 0x00FF_FFFF) << 16)
        | (0x89u64 << 40) // Present, 64-bit TSS available
        | (((tss_limit >> 16) & 0xF) << 48)
        | (((tss_addr >> 24) & 0xFF) << 56);
    let tss_high = tss_addr >> 32;

    let table = GDT.call_once(|| GdtTable {
        entries: [
            0x0000_0000_0000_0000, // 0x00 Null
            0x00AF_9A00_0000_FFFF, // 0x08 Kernel Code (64-bit)
            0x00CF_9200_0000_FFFF, // 0x10 Kernel Data
            0x00CF_F200_0000_FFFF, // 0x18 User Data
            0x00AF_FA00_0000_FFFF, // 0x20 User Code (64-bit)
            tss_low,               // 0x28 TSS Low
            tss_high,              // 0x30 TSS High
        ],
    });

    let gdtr = GdtDescriptor {
        limit: (size_of::<GdtTable>() - 1) as u16,
        base: table as *const GdtTable as u64,
    };

    // SAFETY: `gdtr` points to a `'static` 16-byte aligned GDT with valid 64-bit code/data/TSS descriptors.
    unsafe {
        asm!(
            "lgdt [{gdtr}]",
            "push {kcs}",
            "lea {tmp}, [rip + 2f]",
            "push {tmp}",
            "retfq",
            "2:",
            "mov ds, {kds:x}",
            "mov es, {kds:x}",
            "mov ss, {kds:x}",
            "xor {tmp:e}, {tmp:e}",
            "mov fs, {tmp:x}",
            "mov gs, {tmp:x}",
            "ltr {tss:x}",
            gdtr = in(reg) &gdtr,
            kcs = const KERNEL_CS as u64,
            kds = in(reg) KERNEL_DS,
            tss = in(reg) TSS_SEL,
            tmp = lateout(reg) _,
        );
    }
}
