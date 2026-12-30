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
use core::sync::atomic::Ordering;

use ai_policy::MockPolicyAgent;
use compositor::boot_screen::EarlyBootScreen;
use compositor::color::theme;
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::manager::{PowerAction, WindowManager};
use compositor::window::AppAction;
use desktop_shell::browser::BrowserApp;
use desktop_shell::explorer::FileExplorerApp;
use desktop_shell::installer::InstallerApp;
use desktop_shell::lock_screen::{LockOutcome, LockScreen};
use desktop_shell::monitor::SystemMonitorApp;
use desktop_shell::notepad::NotepadApp;
use desktop_shell::pkg_manager::VulenRtApp;
use desktop_shell::settings::SettingsApp;
use desktop_shell::taskbar::TaskbarShell;
use desktop_shell::terminal::NativeTerminalApp;
use desktop_shell::vfs::ramfs;
use desktop_shell::winexec::WinExecApp;

extern "C" {
    #[allow(dead_code)]
    fn c_fast_fill_span(dst: *mut u32, count: usize, argb: u32);
}

use crate::arch::idt::TICK_COUNT;
use crate::serial::{outb, rdtsc};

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
            (dt_cycles / 2000) as u32
        });
        sched::yield_now();
    }
}

fn handle_power_action(action: PowerAction, lock: &mut LockScreen) {
    match action {
        PowerAction::Sleep => {
            serial_println!("[XenithraOS] Entering low-power Sleep (press key/mouse to wake)...");
            lock.active = true;
            // SAFETY: Halt CPU until next external interrupt (PS/2 key or mouse).
            unsafe {
                asm!("hlt");
            }
        }
        PowerAction::Hibernate => {
            serial_println!("[XenithraOS] Hibernating RAMFS state to /System/hibernate.img & powering off...");
            let _ = ramfs().write().write_file("/System/hibernate.img", "HIBERNATE_STATE_S4_OK\n");
            // SAFETY: ACPI S5 / S4 power-off on QEMU & VirtualBox PIIX4 ports.
            unsafe {
                asm!("cli");
                asm!("out dx, ax", in("dx") 0x604u16, in("ax") 0x2000u16, options(nomem, nostack));
                asm!("out dx, ax", in("dx") 0x4004u16, in("ax") 0x3400u16, options(nomem, nostack));
                loop {
                    asm!("hlt");
                }
            }
        }
        PowerAction::Restart => {
            serial_println!("[XenithraOS] Restarting system via i8042 reset...");
            // SAFETY: Standard x86 PS/2 controller CPU reset command 0xFE.
            unsafe {
                asm!("cli");
                outb(0x64, 0xFE);
                loop {
                    asm!("hlt");
                }
            }
        }
        PowerAction::Shutdown => {
            serial_println!("[XenithraOS] Shutting down via ACPI S5...");
            // SAFETY: QEMU/Bochs (0x604) and VirtualBox PIIX4 (0x4004) ACPI power-off ports.
            unsafe {
                asm!("cli");
                asm!("out dx, ax", in("dx") 0x604u16, in("ax") 0x2000u16, options(nomem, nostack));
                asm!("out dx, ax", in("dx") 0x4004u16, in("ax") 0x3400u16, options(nomem, nostack));
                loop {
                    asm!("hlt");
                }
            }
        }
    }
}

fn exec_termd_bridge(cmd: &str) -> alloc::string::String {
    services::termd::exec_command(cmd, TICK_COUNT.load(Ordering::Relaxed))
}

fn spawn_app_by_id(wm: &mut WindowManager, app_id: &str, file_path: Option<alloc::string::String>) {
    match app_id {
        "browser" => {
            wm.spawn_window(Rect::new(140, 56, 680, 460), Box::new(BrowserApp::new()));
        }
        "terminal" => {
            wm.spawn_window(
                Rect::new(180, 80, 620, 400),
                Box::new(NativeTerminalApp::new(exec_termd_bridge)),
            );
        }
        "installer" => {
            wm.spawn_window(Rect::new(220, 120, 540, 290), Box::new(InstallerApp::new()));
        }
        "explorer" => {
            wm.spawn_window(Rect::new(160, 70, 660, 420), Box::new(FileExplorerApp::new()));
        }
        "monitor" => {
            wm.spawn_window(Rect::new(420, 110, 480, 350), Box::new(SystemMonitorApp::new()));
        }
        "notepad" => {
            wm.spawn_window(Rect::new(260, 130, 500, 360), Box::new(NotepadApp::new(file_path)));
        }
        "settings" => {
            wm.spawn_window(Rect::new(220, 95, 580, 420), Box::new(SettingsApp::new()));
        }
        "packages" => {
            wm.spawn_window(Rect::new(200, 85, 560, 360), Box::new(VulenRtApp::new()));
        }
        "winexec" => {
            let p = file_path.unwrap_or_else(|| alloc::string::String::from("/Programs/calc.exe"));
            wm.spawn_window(Rect::new(240, 110, 520, 340), Box::new(WinExecApp::new(p)));
        }
        _ => {}
    }
}

fn sync_installed_desktop_icons(wm: &mut WindowManager) {
    if let Some(db) = ramfs().read().read_file("/System/packages.db") {
        if db.contains("dotnet-runtime") {
            wm.ensure_desktop_icon(".NET 9", "packages", theme::WEB3_VIOLET);
        }
        if db.contains("python-embedded") {
            wm.ensure_desktop_icon("Python 3", "packages", theme::ACCENT);
        }
        if db.contains("nodejs-v8") {
            wm.ensure_desktop_icon("Node JS", "packages", theme::WEB3_CYAN);
        }
        if db.contains("electron-web3") {
            wm.ensure_desktop_icon("Electron", "packages", theme::WEB3_CYAN);
        }
    }
}

#[no_mangle]
pub extern "C" fn _start() -> ! {
    serial::SERIAL1.lock().init();
    serial::SERIAL2_BRIDGE.lock().init();
    serial_println!("[XenithraOS] Booting x86_64 kernel via Limine...");

    let fb_info = boot::framebuffer_info().expect("Limine framebuffer response missing");
    let width = fb_info.width as usize;
    let height = fb_info.height as usize;
    serial_println!(
        "[XenithraOS] Framebuffer: {}x{}x{} pitch={}",
        width,
        height,
        fb_info.bpp,
        fb_info.pitch
    );

    // 1. Immediately paint Windows-style Blue Boot Screen before heavy init.
    // SAFETY: `fb_info.address` is mapped by Limine for `height * pitch` bytes.
    let boot_splash = unsafe {
        EarlyBootScreen::new(
            fb_info.address as *mut u32,
            width,
            height,
            fb_info.pitch as usize,
        )
    };
    boot_splash.draw_backdrop();
    boot_splash.update_progress(15, "Loading GDT, TSS, IDT & Interrupts...");
    arch::init();

    boot_splash.update_progress(40, "Initializing Frame Allocator & 32 MiB Kernel Heap...");
    mm::init();

    boot_splash.update_progress(65, "Scanning PCI Bus, CPUID & PS/2 I/O Drivers...");
    drivers::pci::scan_pci();
    for line in drivers::pci::summary_lines() {
        serial_println!("[PCI] {}", line);
    }
    if let Some((addr, size)) = boot::ui_module_info() {
        serial_println!("[Limine] Loaded /ui/index.html into RAM at {:#x} ({} bytes)", addr, size);
        let _ = ramfs().write().write_file(
            "/System/ui_bundle.txt",
            &alloc::format!("Loaded /ui/index.html at {:#x} ({} bytes)\n", addr, size),
        );
    }
    drivers::ps2::init(width as i32, height as i32);

    boot_splash.update_progress(85, "Starting svcmgr Backend Services & Node/Electron Stage...");
    svcmgr::register_core_services();
    let _ = svcmgr::SVCMGR.lock().start_all(0);
    services::procd::PROCD.lock().init_system_procs();
    sched::init();
    sched::SCHEDULER.lock().spawn("ai_policy_worker", ai_policy_worker);

    let cmdline = boot::boot_cmdline();
    serial_println!("[XenithraOS] Boot cmdline: {}", cmdline);
    boot_splash.update_progress(100, "Launching XenithraOS Prism Environment...");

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
    if let Some(raw_wp) = boot::wallpaper_module_bytes() {
        wm.set_wallpaper_raw(raw_wp);
        serial_println!("[Limine] Loaded 1280x800 nature wallpaper ({} bytes)", raw_wp.len());
    }
    let mut shell = TaskbarShell::new();
    let mut lock_screen = LockScreen::new();

    if cmdline.contains("mode=cli") {
        // Boot directly into full-screen CLI Shell Mode (`termd`)
        lock_screen.active = false;
        wm.spawn_window(
            Rect::new(86, 38, (width as i32) - 108, (height as i32) - 56),
            Box::new(NativeTerminalApp::new(exec_termd_bridge)),
        );
        wm.render_if_needed(&mut fb, &mut shell, 0, rdtsc());
    } else if cmdline.contains("mode=install") {
        lock_screen.active = false;
        spawn_app_by_id(&mut wm, "installer", None);
        wm.render_if_needed(&mut fb, &mut shell, 0, rdtsc());
    } else {
        // Render Lock Screen immediately before enabling interrupts.
        lock_screen.render(&mut fb, wm.wallpaper_slice());
    }

    // SAFETY: All IDT handlers, GDT, and PS/2 drivers are initialized; enable interrupts.
    unsafe {
        asm!("sti");
    }

    let mut desktop_seeded = false;
    let mut last_frame_tsc = rdtsc();

    loop {
        drivers::ps2::poll_pending();
        // Poll COM2 (`ui_bridge`) with a strict 64-byte cap so it never starves UI input.
        let bridge_ticks = TICK_COUNT.load(Ordering::Relaxed);
        for _ in 0..64 {
            let Some(b) = serial::SERIAL2_BRIDGE.lock().try_read_byte() else {
                break;
            };
            services::ui_bridge::feed_rx_byte(b, bridge_ticks, |resp_line| {
                serial::SERIAL2_BRIDGE.lock().write_line(resp_line);
            });
        }

        if lock_screen.active {
            let mut redraw_lock = false;
            while let Some(ev) = drivers::ps2::pop_event() {
                redraw_lock = true;
                match lock_screen.handle_input(&ev, width as i32, height as i32) {
                    LockOutcome::StayLocked => {}
                    LockOutcome::UnlockUser(user) => {
                        serial_println!("[XenithraOS] Signed in as {}", user);
                        if !desktop_seeded {
                            spawn_app_by_id(&mut wm, "explorer", None);
                            desktop_seeded = true;
                        }
                    }
                    LockOutcome::UnlockGuest => {
                        serial_println!("[XenithraOS] Signed in as Guest (Temporary)");
                        if !desktop_seeded {
                            spawn_app_by_id(&mut wm, "explorer", None);
                            desktop_seeded = true;
                        }
                    }
                    LockOutcome::Power(p) => handle_power_action(p, &mut lock_screen),
                }
            }
            if lock_screen.active && redraw_lock {
                lock_screen.render(&mut fb, wm.wallpaper_slice());
            } else if !lock_screen.active {
                wm.render_if_needed(&mut fb, &mut shell, 0, rdtsc());
            }
            sched::yield_now();
            unsafe {
                asm!("hlt");
            }
            continue;
        }

        while let Some(ev) = drivers::ps2::pop_event() {
            wm.handle_input(&ev, &mut shell);
        }

        if let Some(power) = wm.pending_power.take() {
            handle_power_action(power, &mut lock_screen);
            if lock_screen.active {
                lock_screen.render(&mut fb, wm.wallpaper_slice());
                continue;
            }
        }

        let actions = core::mem::take(&mut wm.pending_actions);
        for act in actions {
            match act {
                AppAction::LaunchApp(id) => spawn_app_by_id(&mut wm, id, None),
                AppAction::OpenTextFile(path) => spawn_app_by_id(&mut wm, "notepad", Some(path)),
                AppAction::OpenExeFile(path) => spawn_app_by_id(&mut wm, "winexec", Some(path)),
                _ => {}
            }
        }

        sync_installed_desktop_icons(&mut wm);

        let ticks = TICK_COUNT.load(Ordering::Relaxed);
        if ticks % 500 == 0 {
            svcmgr::SVCMGR.lock().supervise_tick(ticks);
        }
        wm.tick_apps(&mut shell, ticks / 1000);

        let now_tsc = rdtsc();
        let frame_us = now_tsc.saturating_sub(last_frame_tsc) / 2000;
        wm.render_if_needed(&mut fb, &mut shell, frame_us, now_tsc);
        last_frame_tsc = now_tsc;

        sched::yield_now();
        // SAFETY: Yield CPU until next timer/input IRQ to keep VM host CPU usage low.
        unsafe {
            asm!("hlt");
        }
    }
}
