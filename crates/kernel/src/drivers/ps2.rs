use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicU8, AtomicUsize, Ordering};

use compositor::input::{InputEvent, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use crate::arch::idt::TICK_COUNT;
use crate::serial::{inb, outb};

const PS2_DATA: u16 = 0x60;
const PS2_STATUS: u16 = 0x64;
const PS2_CMD: u16 = 0x64;

const DOUBLE_CLICK_TICKS: u64 = 400; // 400 ms at 1000 Hz PIT

/// Lock-free SPSC ring queue (safe between IRQ1/IRQ12 producer and main-loop consumer).
struct LockFreeInputQueue<const N: usize> {
    head: AtomicUsize,
    tail: AtomicUsize,
    buf: UnsafeCell<[Option<InputEvent>; N]>,
}

// SAFETY: Single producer (IRQs / masked poll) writes `head`, single consumer (`pop_event`) writes `tail`.
unsafe impl<const N: usize> Sync for LockFreeInputQueue<N> {}

impl<const N: usize> LockFreeInputQueue<N> {
    const fn new() -> Self {
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            buf: UnsafeCell::new([None; N]),
        }
    }

    fn push(&self, ev: InputEvent) {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= N {
            return;
        }
        let idx = head & (N - 1);
        // SAFETY: `idx` is exclusively owned by producer until `head` is stored.
        unsafe {
            (*self.buf.get())[idx] = Some(ev);
        }
        self.head.store(head.wrapping_add(1), Ordering::Release);
    }

    fn pop(&self) -> Option<InputEvent> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return None;
        }
        let idx = tail & (N - 1);
        // SAFETY: `idx` is exclusively owned by consumer until `tail` is stored.
        let ev = unsafe { (*self.buf.get())[idx].take() };
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        ev
    }
}

static INPUT_QUEUE: LockFreeInputQueue<256> = LockFreeInputQueue::new();

static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static ALT_DOWN: AtomicBool = AtomicBool::new(false);

static MOUSE_X: AtomicI32 = AtomicI32::new(640);
static MOUSE_Y: AtomicI32 = AtomicI32::new(400);
static SCREEN_W: AtomicI32 = AtomicI32::new(1280);
static SCREEN_H: AtomicI32 = AtomicI32::new(800);

static MOUSE_CYCLE: AtomicU8 = AtomicU8::new(0);
static LAST_MOUSE_TICK: AtomicU64 = AtomicU64::new(0);
static MOUSE_PKT: [AtomicU8; 3] = [AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0)];
static PREV_BUTTONS: AtomicU8 = AtomicU8::new(0);
static LAST_LEFT_DOWN_TICK: AtomicU64 = AtomicU64::new(0);

fn wait_write() {
    for _ in 0..4_096 {
        // SAFETY: Polling PS/2 controller status register 0x64.
        if unsafe { (inb(PS2_STATUS) & 0x02) == 0 } {
            return;
        }
    }
}

fn wait_read() {
    for _ in 0..4_096 {
        // SAFETY: Polling PS/2 controller status register 0x64.
        if unsafe { (inb(PS2_STATUS) & 0x01) != 0 } {
            return;
        }
    }
}

fn drain_output_buffer() {
    for _ in 0..64 {
        // SAFETY: Drain any stale bytes from i8042 output buffer before init.
        unsafe {
            if (inb(PS2_STATUS) & 0x01) == 0 {
                break;
            }
            let _ = inb(PS2_DATA);
        }
    }
}

fn mouse_write(byte: u8) {
    wait_write();
    // SAFETY: Standard i8042 command 0xD4 forwards next byte to auxiliary PS/2 mouse.
    unsafe {
        outb(PS2_CMD, 0xD4);
        wait_write();
        outb(PS2_DATA, byte);
    }
}

pub fn init(screen_w: i32, screen_h: i32) {
    SCREEN_W.store(screen_w, Ordering::Relaxed);
    SCREEN_H.store(screen_h, Ordering::Relaxed);
    MOUSE_X.store(screen_w / 2, Ordering::Relaxed);
    MOUSE_Y.store(screen_h / 2, Ordering::Relaxed);

    // SAFETY: Standard i8042 PS/2 controller & 3-byte PS/2 mouse initialization.
    unsafe {
        drain_output_buffer();

        wait_write();
        outb(PS2_CMD, 0xAE); // Enable primary PS/2 keyboard port
        wait_write();
        outb(PS2_CMD, 0xA8); // Enable auxiliary PS/2 mouse port

        drain_output_buffer();
        wait_write();
        outb(PS2_CMD, 0x20); // Read controller config byte
        wait_read();
        let mut status = inb(PS2_DATA);
        status |= 0x03; // Enable IRQ1 (keyboard) & IRQ12 (mouse)
        status &= !0x30; // Enable both keyboard & mouse clocks
        wait_write();
        outb(PS2_CMD, 0x60);
        wait_write();
        outb(PS2_DATA, status);

        // Reset defaults & enable standard 3-byte mouse streaming
        mouse_write(0xF6);
        wait_read();
        let _ = inb(PS2_DATA);

        mouse_write(0xF4); // Enable data reporting
        wait_read();
        let _ = inb(PS2_DATA);

        drain_output_buffer();
    }
}

/// Polling fallback + VirtualBox focus-switch packet resync watchdog.
pub fn poll_pending() {
    let now = TICK_COUNT.load(Ordering::Relaxed);
    if MOUSE_CYCLE.load(Ordering::Relaxed) != 0
        && now.saturating_sub(LAST_MOUSE_TICK.load(Ordering::Relaxed)) > 250
    {
        MOUSE_CYCLE.store(0, Ordering::Relaxed);
    }
    // Ensure PIC IRQ0/IRQ1/IRQ12 remain unmasked after VM focus switches.
    unsafe {
        outb(0x21, 0b1111_1000);
        outb(0xA1, 0b1110_1111);
    }
    for _ in 0..16 {
        // SAFETY: Reading i8042 status & data ports with interrupts briefly disabled.
        let (has_data, is_mouse, byte) = unsafe {
            core::arch::asm!("cli", options(nomem, nostack));
            let st = inb(PS2_STATUS);
            let res = if (st & 0x01) != 0 {
                (true, (st & 0x20) != 0, inb(PS2_DATA))
            } else {
                (false, false, 0)
            };
            core::arch::asm!("sti", options(nomem, nostack));
            res
        };
        if !has_data {
            break;
        }
        if is_mouse {
            on_mouse_byte(byte);
        } else {
            on_keyboard_scancode(byte);
        }
    }
}

pub fn pop_event() -> Option<InputEvent> {
    INPUT_QUEUE.pop()
}

pub fn on_keyboard_scancode(scancode: u8) {
    let released = (scancode & 0x80) != 0;
    let code = scancode & 0x7F;

    match code {
        0x2A | 0x36 => {
            SHIFT_DOWN.store(!released, Ordering::Relaxed);
            return;
        }
        0x1D => {
            CTRL_DOWN.store(!released, Ordering::Relaxed);
            return;
        }
        0x38 => {
            ALT_DOWN.store(!released, Ordering::Relaxed);
        }
        _ => {}
    }

    let shift = SHIFT_DOWN.load(Ordering::Relaxed);
    let ascii = scancode_to_ascii(code, shift);
    INPUT_QUEUE.push(InputEvent::Key(KeyEvent {
        scancode: code,
        ascii,
        pressed: !released,
        modifiers: KeyModifiers {
            shift,
            ctrl: CTRL_DOWN.load(Ordering::Relaxed),
            alt: ALT_DOWN.load(Ordering::Relaxed),
        },
    }));
}

pub fn on_mouse_byte(byte: u8) {
    let now_tick = TICK_COUNT.load(Ordering::Relaxed);
    let last_tick = LAST_MOUSE_TICK.swap(now_tick, Ordering::Relaxed);
    if now_tick.saturating_sub(last_tick) > 250 {
        MOUSE_CYCLE.store(0, Ordering::Relaxed);
    }
    let cycle = MOUSE_CYCLE.load(Ordering::Relaxed);
    if cycle == 0 && (byte & 0x08) == 0 {
        // Out-of-sync packet byte; wait for byte 0 with always-1 bit 3 set.
        return;
    }
    MOUSE_PKT[cycle as usize].store(byte, Ordering::Relaxed);
    let next_cycle = cycle + 1;
    if next_cycle < 3 {
        MOUSE_CYCLE.store(next_cycle, Ordering::Relaxed);
        return;
    }
    MOUSE_CYCLE.store(0, Ordering::Relaxed);

    let flags = MOUSE_PKT[0].load(Ordering::Relaxed);
    let dx = MOUSE_PKT[1].load(Ordering::Relaxed) as i8 as i32;
    let dy = MOUSE_PKT[2].load(Ordering::Relaxed) as i8 as i32;

    let sw = SCREEN_W.load(Ordering::Relaxed);
    let sh = SCREEN_H.load(Ordering::Relaxed);
    let nx = (MOUSE_X.load(Ordering::Relaxed) + dx).clamp(0, sw - 1);
    let ny = (MOUSE_Y.load(Ordering::Relaxed) - dy).clamp(0, sh - 1);
    MOUSE_X.store(nx, Ordering::Relaxed);
    MOUSE_Y.store(ny, Ordering::Relaxed);

    let buttons = flags & 0x07;
    let prev = PREV_BUTTONS.swap(buttons, Ordering::Relaxed);

    if dx != 0 || dy != 0 {
        INPUT_QUEUE.push(InputEvent::Mouse(MouseEvent {
            x: nx,
            y: ny,
            kind: MouseEventKind::Move,
        }));
    }

    if (buttons & 1) != (prev & 1) {
        if (buttons & 1) != 0 {
            let now = TICK_COUNT.load(Ordering::Relaxed);
            let last = LAST_LEFT_DOWN_TICK.swap(now, Ordering::Relaxed);
            let kind = if now.saturating_sub(last) <= DOUBLE_CLICK_TICKS {
                MouseEventKind::DoubleClick(MouseButton::Left)
            } else {
                MouseEventKind::ButtonDown(MouseButton::Left)
            };
            INPUT_QUEUE.push(InputEvent::Mouse(MouseEvent { x: nx, y: ny, kind }));
        } else {
            INPUT_QUEUE.push(InputEvent::Mouse(MouseEvent {
                x: nx,
                y: ny,
                kind: MouseEventKind::ButtonUp(MouseButton::Left),
            }));
        }
    }

    if (buttons & 2) != (prev & 2) {
        let kind = if (buttons & 2) != 0 {
            MouseEventKind::ButtonDown(MouseButton::Right)
        } else {
            MouseEventKind::ButtonUp(MouseButton::Right)
        };
        INPUT_QUEUE.push(InputEvent::Mouse(MouseEvent { x: nx, y: ny, kind }));
    }
}

fn scancode_to_ascii(code: u8, shift: bool) -> Option<char> {
    const NORMAL: &[u8; 58] =
        b"\0\x1b1234567890-=\x08\tqwertyuiop[]\n\0asdfghjkl;'`\0\\zxcvbnm,./\0*\0 ";
    const SHIFTED: &[u8; 58] =
        b"\0\x1b!@#$%^&*()_+\x08\tQWERTYUIOP{}\n\0ASDFGHJKL:\"~\0|ZXCVBNM<>?\0*\0 ";
    let table = if shift { SHIFTED } else { NORMAL };
    table.get(code as usize).copied().filter(|&b| b != 0).map(|b| b as char)
}
