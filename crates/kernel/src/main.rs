#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]

extern crate alloc;

mod arch;
mod boot;
mod drivers;
mod mm;
mod sched;
mod serial;

use alloc::boxed::Box;
use core::arch::asm;
use core::panic::PanicInfo;
use core::ptr::NonNull;
use core::sync::atomic::Ordering;

use ai_policy::MockPolicyAgent;
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::manager::WindowManager;
use compositor::window::AppAction;
use desktop_shell::explorer::FileExplorerApp;
use desktop_shell::monitor::SystemMonitorApp;
use desktop_shell::notepad::NotepadApp;
use desktop_shell::settings::SettingsApp;
use desktop_shell::taskbar::TaskbarShell;

use crate::arch::idt::TICK_COUNT;
use crate::boot::FRAMEBUFFER_REQUEST;
use crate::serial::rdtsc;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    serial_println!("[KERNEL PANIC] {}", info);
    loop {
        // SAFETY: Halt CPU permanently on unrecoverable panic.
        unsafe {
            asm!("cli; hlt");
        }
    }
}

/// Deferred AI Policy worker thread entry (runs outside IRQs & compositor blit loop).
extern "C" fn ai_policy_worker() -> ! {
    let mut agent = MockPolicyAgent::new();
    agent.enable_mock_model();
    loop {
        let t0 = rdtsc();
        let _hints = agent.tick(128, || {
            let dt_cycles = rdtsc().saturating_sub(t0);
            // Approximate cycles -> us (assuming ~2 GHz virtualized TSC)
            (dt_cycles / 2000) as u32
        });
        sched::SCHEDULER.lock().yield_now();
    }
}

fn spawn_app_by_id(wm: &mut WindowManager, app_id: &str, file_path: Option<alloc::string::String>) {
    match app_id {
        "explorer" => {
            wm.spawn_window(Rect::new(160, 70, 620, 420), Box::new(FileExplorerApp::new()));
        }
        "monitor" => {
            wm.spawn_window(Rect::new(420, 110, 460, 340), Box::new(SystemMonitorApp::new()));
        }
        "notepad" => {
            wm.spawn_window(Rect::new(260, 130, 500, 360), Box::new(NotepadApp::new(file_path)));
        }
        "settings" => {
            wm.spawn_window(Rect::new(220, 95, 560, 380), Box::new(SettingsApp::new()));
        }
        _ => {}
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    serial::SERIAL1.lock().init();
    serial_println!("[XenithraOS] Booting x86_64 kernel via Limine...");

    arch::init();
    mm::init();
    sched::init();
    sched::SCHEDULER.lock().spawn("ai_policy_worker", ai_policy_worker);

    // SAFETY: Limine populates `FRAMEBUFFER_REQUEST.response` before `_start`.
    let fb_info = unsafe {
        let resp = NonNull::new(FRAMEBUFFER_REQUEST.response as *mut boot::FramebufferResponse)
            .expect("Limine framebuffer response missing");
        let fb_ptr = *resp.as_ref().framebuffers;
        &*fb_ptr
    };

    let width = fb_info.width as usize;
    let height = fb_info.height as usize;
    serial_println!(
        "[XenithraOS] Framebuffer: {}x{}x{} pitch={}",
        width,
        height,
        fb_info.bpp,
        fb_info.pitch
    );

    drivers::ps2::init(width as i32, height as i32);

    // SAFETY: Limine maps the linear framebuffer at `fb_info.address` with `height * pitch` bytes.
    let mut fb = unsafe {
        DoubleBufferedFb::new(
            fb_info.address as *mut u32,
            width,
            height,
            fb_info.pitch as usize,
        )
    };

    let mut wm = WindowManager::new(width as i32, height as i32);
    let mut shell = TaskbarShell::new();

    // Launch initial desktop windows so the user immediately sees the Fluent desktop.
    spawn_app_by_id(&mut wm, "explorer", None);
    spawn_app_by_id(&mut wm, "monitor", None);

    // SAFETY: All IDT handlers, GDT, and PS/2 drivers are initialized; enable interrupts.
    unsafe {
        asm!("sti");
    }

    let mut last_frame_tsc = rdtsc();
    loop {
        while let Some(ev) = drivers::ps2::pop_event() {
            wm.handle_input(&ev, &mut shell);
        }

        let actions = core::mem::take(&mut wm.pending_actions);
        for act in actions {
            match act {
                AppAction::LaunchApp(id) => spawn_app_by_id(&mut wm, id, None),
                AppAction::OpenTextFile(path) => spawn_app_by_id(&mut wm, "notepad", Some(path)),
                _ => {}
            }
        }

        let ticks = TICK_COUNT.load(Ordering::Relaxed);
        wm.tick_apps(&mut shell, ticks / 1000);

        let now_tsc = rdtsc();
        let frame_us = now_tsc.saturating_sub(last_frame_tsc) / 2000;
        wm.render_if_needed(&mut fb, &mut shell, frame_us, now_tsc);
        last_frame_tsc = now_tsc;

        sched::SCHEDULER.lock().yield_now();
        // SAFETY: Yield CPU until next timer/input IRQ to keep QEMU host CPU usage low.
        unsafe {
            asm!("hlt");
        }
    }
}
