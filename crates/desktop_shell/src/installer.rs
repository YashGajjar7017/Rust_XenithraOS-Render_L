use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::ramfs;

/// Try / Install Live System Wizard (shown when booted with `mode=install`).
pub struct InstallerApp {
    progress: u8,
    installing: bool,
    status: String,
}

impl InstallerApp {
    pub fn new() -> Self {
        Self {
            progress: 0,
            installing: false,
            status: String::from("Choose 'Install System' or close to Try Live Desktop."),
        }
    }
}

impl WindowApp for InstallerApp {
    fn title(&self) -> &str {
        "XenithraOS Installer & Live Setup"
    }

    fn app_id(&self) -> &'static str {
        "installer"
    }

    fn tick(&mut self) -> bool {
        if self.installing && self.progress < 100 {
            self.progress = self.progress.saturating_add(10);
            if self.progress >= 100 {
                self.installing = false;
                self.status = String::from("System staged to RAMFS /System/installed.flag!");
                let _ = ramfs().write().write_file("/System/installed.flag", "XENITHRA_INSTALLED=1\n");
            }
            return true;
        }
        false
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        canvas.fill_rounded_rect(14, 12, w - 28, 44, 8, theme::WINDOW_SURFACE);
        canvas.draw_text(26, 28, "Welcome to XenithraOS Prism Installer", theme::WEB3_CYAN, 1);

        canvas.draw_text(20, 74, "Target: Virtual Disk / Live RAMFS Environment", theme::TEXT_PRIMARY, 1);
        canvas.draw_text(20, 96, "Components: Kernel + svcmgr + Aurora GUI + Node/Electron Payload", theme::TEXT_SECONDARY, 1);

        canvas.fill_rounded_rect(20, 128, 170, 34, 8, theme::ACCENT);
        canvas.draw_text(40, 141, "Install System", theme::TEXT_PRIMARY, 1);

        canvas.fill_rounded_rect(206, 128, 170, 34, 8, Color::rgb(46, 148, 102));
        canvas.draw_text(224, 141, "Try Live Desktop", theme::TEXT_PRIMARY, 1);

        canvas.fill_rounded_rect(20, 180, w - 40, 20, 6, Color::rgb(18, 22, 32));
        let fill_w = (((w - 40) as u32 * self.progress as u32) / 100) as i32;
        if fill_w > 0 {
            canvas.fill_rounded_rect(20, 180, fill_w.max(8), 20, 6, Color::rgb(46, 232, 142));
        }
        let pct = format!("{}%  -  {}", self.progress, self.status);
        canvas.draw_text(20, 214, &pct, theme::TEXT_PRIMARY, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        let InputEvent::Mouse(m) = event else {
            return AppAction::None;
        };
        if !matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
            return AppAction::None;
        }
        if Rect::new(20, 128, 170, 34).contains(m.x, m.y) {
            self.installing = true;
            self.progress = 10;
            self.status = String::from("Staging kernel & UI runtime...");
            return AppAction::Redraw;
        }
        if Rect::new(206, 128, 170, 34).contains(m.x, m.y) {
            return AppAction::Close;
        }
        AppAction::None
    }
}
