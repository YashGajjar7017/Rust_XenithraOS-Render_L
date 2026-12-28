use core::arch::asm;
use core::mem::size_of;
use core::sync::atomic::{AtomicU64, Ordering};

use ai_policy::syscall_abi::{SYS_AI_GET_HINTS, SYS_AI_POLL_TELEMETRY, SYS_AI_SUBMIT_HINTS};
use ai_policy::{PolicyHints, TelemetryEventKind, TelemetrySample, ACTIVE_HINTS, TELEMETRY_RING};

use crate::arch::gdt::KERNEL_CS;
use crate::drivers::ps2;
use crate::serial::{inb, outb, rdtsc};
use crate::serial_println;

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;
const PIT_CMD: u16 = 0x43;
const PIT_CH0: u16 = 0x40;

pub static TICK_COUNT: AtomicU64 = AtomicU64::new(0);

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct IdtEntry {
    offset_low: u16,
    selector: u16,
    ist: u8,
    type_attr: u8,
    offset_mid: u16,
    offset_high: u32,
    zero: u32,
}

impl IdtEntry {
    const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            zero: 0,
        }
    }

    fn new(handler: u64, ist: u8, dpl: u8) -> Self {
        Self {
            offset_low: (handler & 0xFFFF) as u16,
            selector: KERNEL_CS,
            ist,
            type_attr: 0x8E | ((dpl & 3) << 5),
            offset_mid: ((handler >> 16) & 0xFFFF) as u16,
            offset_high: ((handler >> 32) & 0xFFFF_FFFF) as u32,
            zero: 0,
        }
    }
}

#[repr(C, packed)]
struct IdtDescriptor {
    limit: u16,
    base: u64,
}

#[repr(C)]
#[derive(Debug)]
pub struct InterruptFrame {
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry::missing(); 256];

extern "x86-interrupt" fn isr_divide_error(frame: InterruptFrame) {
    serial_println!("[EXC] #DE Divide Error at RIP={:#x}", frame.rip);
    loop {
        unsafe { asm!("hlt") }
    }
}

extern "x86-interrupt" fn isr_double_fault(frame: InterruptFrame, err: u64) -> ! {
    serial_println!("[EXC] #DF Double Fault err={:#x} RIP={:#x}", err, frame.rip);
    loop {
        unsafe { asm!("hlt") }
    }
}

extern "x86-interrupt" fn isr_gp_fault(frame: InterruptFrame, err: u64) {
    serial_println!("[EXC] #GP General Protection err={:#x} RIP={:#x}", err, frame.rip);
    loop {
        unsafe { asm!("hlt") }
    }
}

extern "x86-interrupt" fn isr_page_fault(frame: InterruptFrame, err: u64) {
    let cr2: u64;
    // SAFETY: Reading CR2 in #PF handler gives the faulting virtual address.
    unsafe {
        asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack, preserves_flags));
    }
    TELEMETRY_RING.push(TelemetrySample {
        timestamp_tsc: rdtsc(),
        value: cr2,
        aux: err as u32,
        kind: TelemetryEventKind::PageFault,
        cpu_id: 0,
    });
    serial_println!("[EXC] #PF addr={:#x} err={:#x} RIP={:#x}", cr2, err, frame.rip);
    loop {
        unsafe { asm!("hlt") }
    }
}

extern "x86-interrupt" fn irq_timer(_frame: InterruptFrame) {
    TICK_COUNT.fetch_add(1, Ordering::Relaxed);
    // [STUB: Local APIC EOI] Using 8259 PIC EOI for reliable QEMU BIOS/UEFI IRQ0 delivery.
    unsafe {
        outb(PIC1_CMD, 0x20);
    }
}

extern "x86-interrupt" fn irq_keyboard(_frame: InterruptFrame) {
    // SAFETY: Reading PS/2 data port 0x60 in IRQ1 handler.
    let scancode = unsafe { inb(0x60) };
    ps2::on_keyboard_scancode(scancode);
    unsafe {
        outb(PIC1_CMD, 0x20);
    }
}

extern "x86-interrupt" fn irq_mouse(_frame: InterruptFrame) {
    // SAFETY: Reading PS/2 data port 0x60 in IRQ12 handler.
    let byte = unsafe { inb(0x60) };
    ps2::on_mouse_byte(byte);
    unsafe {
        outb(PIC2_CMD, 0x20);
        outb(PIC1_CMD, 0x20);
    }
}

extern "x86-interrupt" fn isr_syscall(_frame: InterruptFrame) {
    // Syscall ABI stub (`int 0x80`): dispatches AI policy & telemetry syscalls.
    // Register convention: RAX=syscall_nr, RDI=arg0, RSI=arg1.
    let nr: usize;
    let arg0: usize;
    // SAFETY: Reading caller's RAX/RDI registers on syscall entry.
    unsafe {
        asm!("", out("rax") nr, out("rdi") arg0, options(nomem, nostack));
    }
    match nr {
        SYS_AI_GET_HINTS => {
            if arg0 != 0 {
                let hints = *ACTIVE_HINTS.read();
                // SAFETY: Caller passes a valid user/kernel `PolicyHints` pointer in RDI.
                unsafe {
                    core::ptr::write(arg0 as *mut PolicyHints, hints);
                }
            }
        }
        SYS_AI_SUBMIT_HINTS => {
            if arg0 != 0 {
                // SAFETY: Caller passes a valid `PolicyHints` pointer; kernel clamps all bounds.
                let raw = unsafe { core::ptr::read(arg0 as *const PolicyHints) };
                *ACTIVE_HINTS.write() = raw.clamp();
            }
        }
        SYS_AI_POLL_TELEMETRY => {
            // Draining is handled via `TELEMETRY_RING::pop()` in the policy daemon.
        }
        _ => {}
    }
}

fn remap_pic_and_pit() {
    // SAFETY: Standard 8259 PIC initialization & 1000 Hz PIT Channel 0 setup.
    unsafe {
        outb(PIC1_CMD, 0x11);
        outb(PIC2_CMD, 0x11);
        outb(PIC1_DATA, 0x20); // IRQ0..7 -> 0x20..0x27
        outb(PIC2_DATA, 0x28); // IRQ8..15 -> 0x28..0x2F
        outb(PIC1_DATA, 0x04);
        outb(PIC2_DATA, 0x02);
        outb(PIC1_DATA, 0x01);
        outb(PIC2_DATA, 0x01);

        // Unmask IRQ0 (timer), IRQ1 (keyboard), IRQ2 (cascade), IRQ12 (mouse)
        outb(PIC1_DATA, 0b1111_1000);
        outb(PIC2_DATA, 0b1110_1111);

        // PIT 1000 Hz (1193182 / 1000 = 1193)
        let divisor: u16 = 1193;
        outb(PIT_CMD, 0x36);
        outb(PIT_CH0, (divisor & 0xFF) as u8);
        outb(PIT_CH0, (divisor >> 8) as u8);
    }
}

pub fn init() {
    remap_pic_and_pit();

    // SAFETY: Populating static IDT before enabling interrupts (`sti`).
    unsafe {
        IDT[0] = IdtEntry::new(isr_divide_error as *const () as u64, 0, 0);
        IDT[8] = IdtEntry::new(isr_double_fault as *const () as u64, 1, 0);
        IDT[13] = IdtEntry::new(isr_gp_fault as *const () as u64, 0, 0);
        IDT[14] = IdtEntry::new(isr_page_fault as *const () as u64, 0, 0);
        IDT[0x20] = IdtEntry::new(irq_timer as *const () as u64, 0, 0);
        IDT[0x21] = IdtEntry::new(irq_keyboard as *const () as u64, 0, 0);
        IDT[0x2C] = IdtEntry::new(irq_mouse as *const () as u64, 0, 0);
        IDT[0x80] = IdtEntry::new(isr_syscall as *const () as u64, 0, 3);

        let idtr = IdtDescriptor {
            limit: (size_of::<[IdtEntry; 256]>() - 1) as u16,
            base: core::ptr::addr_of!(IDT) as u64,
        };
        asm!("lidt [{}]", in(reg) &idtr, options(nostack));
    }
}
