use core::fmt;
use spin::Mutex;

const COM1: u16 = 0x3F8;
const COM2: u16 = 0x2F8;

pub static SERIAL1: Mutex<SerialPort> = Mutex::new(SerialPort { port: COM1 });
pub static SERIAL2_BRIDGE: Mutex<SerialPort> = Mutex::new(SerialPort { port: COM2 });

pub struct SerialPort {
    port: u16,
}

impl SerialPort {
    pub fn init(&self) {
        // SAFETY: Standard x86 COM1 I/O ports (0x3F8..0x3FD) for serial logging.
        unsafe {
            outb(self.port + 1, 0x00); // Disable interrupts
            outb(self.port + 3, 0x80); // Enable DLAB
            outb(self.port + 0, 0x03); // 38400 baud (lo)
            outb(self.port + 1, 0x00); // (hi)
            outb(self.port + 3, 0x03); // 8N1
            outb(self.port + 2, 0xC7); // Enable FIFO
            outb(self.port + 4, 0x0B); // IRQs enabled, RTS/DSR set
        }
    }

    fn is_transmit_empty(&self) -> bool {
        // SAFETY: Reading Line Status Register (COM1 + 5).
        unsafe { (inb(self.port + 5) & 0x20) != 0 }
    }

    pub fn write_byte(&self, byte: u8) {
        while !self.is_transmit_empty() {
            core::hint::spin_loop();
        }
        // SAFETY: Writing byte to UART Transmit Holding Buffer.
        unsafe {
            outb(self.port, byte);
        }
    }

    pub fn try_read_byte(&self) -> Option<u8> {
        // SAFETY: Reading Line Status Register (port + 5). `0xFF` means no UART hardware
        // is attached on this port (e.g. COM2 absent in VirtualBox), so return None.
        unsafe {
            let lsr = inb(self.port + 5);
            if lsr == 0xFF || (lsr & 0x01) == 0 {
                None
            } else {
                Some(inb(self.port))
            }
        }
    }

    pub fn write_line(&self, s: &str) {
        for b in s.bytes() {
            self.write_byte(b);
        }
        self.write_byte(b'\n');
    }
}

impl fmt::Write for SerialPort {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(b);
        }
        Ok(())
    }
}

#[inline]
pub unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    core::arch::asm!("in al, dx", out("al") val, in("dx") port, options(nomem, nostack, preserves_flags));
    val
}

#[inline]
pub fn rdtsc() -> u64 {
    let lo: u32;
    let hi: u32;
    // SAFETY: `rdtsc` is always valid in ring 0 on x86_64.
    unsafe {
        core::arch::asm!("rdtsc", out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags));
    }
    ((hi as u64) << 32) | (lo as u64)
}

#[macro_export]
macro_rules! serial_print {
    ($($arg:tt)*) => {{
        use core::fmt::Write;
        let _ = write!($crate::serial::SERIAL1.lock(), $($arg)*);
    }};
}

#[macro_export]
macro_rules! serial_println {
    () => ($crate::serial_print!("\n"));
    ($($arg:tt)*) => ($crate::serial_print!("{}\n", format_args!($($arg)*)));
}
