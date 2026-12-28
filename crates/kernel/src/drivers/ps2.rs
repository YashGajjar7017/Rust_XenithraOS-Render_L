use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicU8, Ordering};
use spin::Mutex;

use compositor::input::{InputEvent, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use crate::arch::idt::TICK_COUNT;
use crate::serial::{inb, outb};

const PS2_DATA: u16 = 0x60;
const PS2_STATUS: u16 = 0x64;
const PS2_CMD: u16 = 0x64;

const DOUBLE_CLICK_TICKS: u64 = 400; // 400 ms at 1000 Hz PIT

/// Fixed-capacity ring queue of decoded input events consumed by the compositor.
struct InputQueue {
    buf: [Option<InputEvent>; 128],
    head: usize,
    tail: usize,
}

impl InputQueue {
    const fn new() -> Self {
        Self {
            buf: [None; 128],
            head: 0,
            tail: 0,
        }
    }

    fn push(&mut self, ev: InputEvent) {
        let next = (self.head + 1) % self.buf.len();
        if next != self.tail {
            self.buf[self.head] = Some(ev);
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<InputEvent> {
        if self.tail == self.head {
            return None;
        }
        let ev = self.buf[self.tail].take();
        self.tail = (self.tail + 1) % self.buf.len();
        ev
    }
}

static INPUT_QUEUE: Mutex<InputQueue> = Mutex::new(InputQueue::new());

static SHIFT_DOWN: AtomicBool = AtomicBool::new(false);
static CTRL_DOWN: AtomicBool = AtomicBool::new(false);
static ALT_DOWN: AtomicBool = AtomicBool::new(false);

static MOUSE_X: AtomicI32 = AtomicI32::new(640);
static MOUSE_Y: AtomicI32 = AtomicI32::new(400);
static SCREEN_W: AtomicI32 = AtomicI32::new(1280);
static SCREEN_H: AtomicI32 = AtomicI32::new(800);

static MOUSE_CYCLE: AtomicU8 = AtomicU8::new(0);
static MOUSE_PKT: Mutex<[u8; 4]> = Mutex::new([0; 4]);
static PREV_BUTTONS: AtomicU8 = AtomicU8::new(0);
static LAST_LEFT_DOWN_TICK: AtomicU64 = AtomicU64::new(0);
static INTELLIMOUSE_ENABLED: AtomicBool = AtomicBool::new(false);

fn wait_write() {
    for _ in 0..100_000 {
        // SAFETY: Polling PS/2 controller status register 0x64.
        if unsafe { (inb(PS2_STATUS) & 0x02) == 0 } {
            return;
        }
    }
}

fn wait_read() {
    for _ in 0..100_000 {
        // SAFETY: Polling PS/2 controller status register 0x64.
        if unsafe { (inb(PS2_STATUS) & 0x01) != 0 } {
            return;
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

    // SAFETY: Standard i8042 PS/2 controller & auxiliary mouse initialization.
    unsafe {
        wait_write();
        outb(PS2_CMD, 0xA8); // Enable auxiliary mouse device

        wait_write();
        outb(PS2_CMD, 0x20); // Read controller config byte
        wait_read();
        let mut status = inb(PS2_DATA);
        status |= 0x03; // Enable IRQ1 (keyboard) & IRQ12 (mouse)
        status &= !0x20; // Enable mouse clock
        wait_write();
        outb(PS2_CMD, 0x60);
        wait_write();
        outb(PS2_DATA, status);

        // Reset defaults & enable mouse streaming
        mouse_write(0xF6);
        wait_read();
        let _ = inb(PS2_DATA);

        // Attempt IntelliMouse scroll-wheel magic sequence (sample rates 200, 100, 80)
        for rate in [200u8, 100, 80] {
            mouse_write(0xF3);
            wait_read();
            let _ = inb(PS2_DATA);
            mouse_write(rate);
            wait_read();
            let _ = inb(PS2_DATA);
        }
        mouse_write(0xF2); // Get device ID
        wait_read();
        let _ack = inb(PS2_DATA);
        wait_read();
        let dev_id = inb(PS2_DATA);
        if dev_id == 3 || dev_id == 4 {
            INTELLIMOUSE_ENABLED.store(true, Ordering::Relaxed);
        }

        mouse_write(0xF4); // Enable data reporting
        wait_read();
        let _ = inb(PS2_DATA);
    }
}

pub fn pop_event() -> Option<InputEvent> {
    INPUT_QUEUE.lock().pop()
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
    let ev = InputEvent::Key(KeyEvent {
        scancode: code,
        ascii,
        pressed: !released,
        modifiers: KeyModifiers {
            shift,
            ctrl: CTRL_DOWN.load(Ordering::Relaxed),
            alt: ALT_DOWN.load(Ordering::Relaxed),
        },
    });
    INPUT_QUEUE.lock().push(ev);
}

pub fn on_mouse_byte(byte: u8) {
    let cycle = MOUSE_CYCLE.load(Ordering::Relaxed);
    let pkt_len = if INTELLIMOUSE_ENABLED.load(Ordering::Relaxed) { 4 } else { 3 };

    let mut pkt = MOUSE_PKT.lock();
    if cycle == 0 && (byte & 0x08) == 0 {
        // Out-of-sync packet byte; discard until bit 3 is set.
        return;
    }
    pkt[cycle as usize] = byte;
    let next_cycle = cycle + 1;
    if next_cycle < pkt_len {
        MOUSE_CYCLE.store(next_cycle, Ordering::Relaxed);
        return;
    }
    MOUSE_CYCLE.store(0, Ordering::Relaxed);

    let flags = pkt[0];
    let dx = pkt[1] as i8 as i32;
    let dy = pkt[2] as i8 as i32;
    let dz = if pkt_len == 4 { pkt[3] as i8 } else { 0 };
    drop(pkt);

    let sw = SCREEN_W.load(Ordering::Relaxed);
    let sh = SCREEN_H.load(Ordering::Relaxed);
    let nx = (MOUSE_X.load(Ordering::Relaxed) + dx).clamp(0, sw - 1);
    let ny = (MOUSE_Y.load(Ordering::Relaxed) - dy).clamp(0, sh - 1);
    MOUSE_X.store(nx, Ordering::Relaxed);
    MOUSE_Y.store(ny, Ordering::Relaxed);

    let buttons = flags & 0x07;
    let prev = PREV_BUTTONS.swap(buttons, Ordering::Relaxed);
    let mut q = INPUT_QUEUE.lock();

    if dx != 0 || dy != 0 {
        q.push(InputEvent::Mouse(MouseEvent {
            x: nx,
            y: ny,
            kind: MouseEventKind::Move,
        }));
    }

    // Left button transitions + double-click detection
    if (buttons & 1) != (prev & 1) {
        if (buttons & 1) != 0 {
            let now = TICK_COUNT.load(Ordering::Relaxed);
            let last = LAST_LEFT_DOWN_TICK.swap(now, Ordering::Relaxed);
            let kind = if now.saturating_sub(last) <= DOUBLE_CLICK_TICKS {
                MouseEventKind::DoubleClick(MouseButton::Left)
            } else {
                MouseEventKind::ButtonDown(MouseButton::Left)
            };
            q.push(InputEvent::Mouse(MouseEvent { x: nx, y: ny, kind }));
        } else {
            q.push(InputEvent::Mouse(MouseEvent {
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
        q.push(InputEvent::Mouse(MouseEvent { x: nx, y: ny, kind }));
    }

    if dz != 0 {
        q.push(InputEvent::Mouse(MouseEvent {
            x: nx,
            y: ny,
            kind: MouseEventKind::Scroll(dz),
        }));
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
