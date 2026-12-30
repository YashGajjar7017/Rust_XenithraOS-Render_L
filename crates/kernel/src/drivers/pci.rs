//! PCI Configuration Space Enumerator (ports 0xCF8 / 0xCFC) & CPUID Info.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

const PCI_CONFIG_ADDR: u16 = 0x0CF8;
const PCI_CONFIG_DATA: u16 = 0x0CFC;

#[derive(Debug, Clone)]
pub struct PciDevice {
    pub bus: u8,
    pub slot: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
}

impl PciDevice {
    pub fn class_name(&self) -> &'static str {
        match (self.class_code, self.subclass) {
            (0x01, 0x01) => "IDE Storage",
            (0x01, 0x06) => "AHCI SATA",
            (0x01, 0x08) => "NVMe Controller",
            (0x02, 0x00) => "Ethernet NIC",
            (0x03, 0x00) => "VGA / VirtIO-GPU",
            (0x06, 0x00) => "Host Bridge",
            (0x06, 0x01) => "ISA/LPC Bridge",
            (0x0C, 0x03) => "USB Controller",
            _ => "PCI Device",
        }
    }
}

pub static PCI_DEVICES: Mutex<Vec<PciDevice>> = Mutex::new(Vec::new());

#[inline]
unsafe fn outl(port: u16, val: u32) {
    core::arch::asm!("out dx, eax", in("dx") port, in("eax") val, options(nomem, nostack, preserves_flags));
}

#[inline]
unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    core::arch::asm!("in eax, dx", out("eax") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

fn pci_read_u32(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    let addr = 0x8000_0000u32
        | ((bus as u32) << 16)
        | ((slot as u32) << 11)
        | ((func as u32) << 8)
        | ((offset as u32) & 0xFC);
    // SAFETY: Standard x86 PCI Type 1 configuration mechanism (0xCF8/0xCFC).
    unsafe {
        outl(PCI_CONFIG_ADDR, addr);
        inl(PCI_CONFIG_DATA)
    }
}

/// Scans PCI Bus 0..=1 for VGA/VirtIO-GPU, storage, network, and USB controllers.
pub fn scan_pci() {
    let mut devs = PCI_DEVICES.lock();
    devs.clear();
    for bus in 0..=1u8 {
        for slot in 0..32u8 {
            let id = pci_read_u32(bus, slot, 0, 0x00);
            let vendor_id = (id & 0xFFFF) as u16;
            if vendor_id == 0xFFFF {
                continue;
            }
            let device_id = ((id >> 16) & 0xFFFF) as u16;
            let class_reg = pci_read_u32(bus, slot, 0, 0x08);
            let class_code = ((class_reg >> 24) & 0xFF) as u8;
            let subclass = ((class_reg >> 16) & 0xFF) as u8;
            devs.push(PciDevice {
                bus,
                slot,
                vendor_id,
                device_id,
                class_code,
                subclass,
            });
        }
    }
}

/// Returns CPU vendor string via `cpuid` leaf 0.
pub fn cpu_vendor() -> String {
    let ebx: u32;
    let ecx: u32;
    let edx: u32;
    // SAFETY: `cpuid` leaf 0 is supported on all x86_64 CPUs; rbx is preserved manually.
    unsafe {
        core::arch::asm!(
            "push rbx",
            "xor eax, eax",
            "cpuid",
            "mov {0:e}, ebx",
            "pop rbx",
            out(reg) ebx,
            out("ecx") ecx,
            out("edx") edx,
            out("eax") _,
        );
    }
    let mut bytes = [0u8; 12];
    bytes[0..4].copy_from_slice(&ebx.to_le_bytes());
    bytes[4..8].copy_from_slice(&edx.to_le_bytes());
    bytes[8..12].copy_from_slice(&ecx.to_le_bytes());
    String::from(core::str::from_utf8(&bytes).unwrap_or("x86_64"))
}

pub fn summary_lines() -> Vec<String> {
    let devs = PCI_DEVICES.lock();
    let mut lines = Vec::new();
    lines.push(format!("CPU: {} (x86_64)  |  PCI Devices: {}", cpu_vendor(), devs.len()));
    for d in devs.iter().take(5) {
        lines.push(format!(
            "  [{:02x}:{:02x}] {:04x}:{:04x} {}",
            d.bus, d.slot, d.vendor_id, d.device_id, d.class_name()
        ));
    }
    lines
}
