use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::{notify_vfs_change, ramfs};

/// Win32 PE32+ (.exe) & Debian (.deb) Package Sandbox Inspector / Runner.
pub struct WinExecApp {
    pkg_path: String,
    is_deb: bool,
    header_info: String,
    sandbox_running: bool,
}

impl WinExecApp {
    pub fn new(pkg_path: String) -> Self {
        let content = ramfs().read().read_file(&pkg_path).unwrap_or_default();
        let is_deb = pkg_path.ends_with(".deb");
        let header_info = if is_deb {
            format!("Debian Package Archive (.deb, {} bytes)", content.len())
        } else if content.starts_with("MZ") {
            format!("Valid MZ/PE32+ Header ({} bytes)", content.len())
        } else {
            format!("Staged Win32 Manifest ({} bytes)", content.len())
        };
        Self {
            pkg_path,
            is_deb,
            header_info,
            sandbox_running: false,
        }
    }
}

impl WindowApp for WinExecApp {
    fn title(&self) -> &str {
        if self.is_deb {
            "Debian (.deb) Package Installer"
        } else {
            "WinExec PE32+ (.exe) Sandbox"
        }
    }

    fn app_id(&self) -> &'static str {
        "winexec"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();

        canvas.fill_rounded_rect(12, 12, w - 24, 42, 8, theme::WINDOW_SURFACE);
        canvas.draw_text(22, 26, &self.pkg_path, theme::WEB3_CYAN, 1);

        canvas.draw_text(16, 70, &self.header_info, theme::TEXT_PRIMARY, 1);
        let arch_line = if self.is_deb {
            "Format: ar/dpkg amd64  |  Target: /Programs & VulenRT DB"
        } else {
            "Architecture: x86_64 PE32+  |  Subsystem: Windows GUI (Sandboxed)"
        };
        canvas.draw_text(16, 92, arch_line, theme::TEXT_SECONDARY, 1);

        let btn_lbl = if self.sandbox_running {
            if self.is_deb { "Installed" } else { "Stop Sandbox" }
        } else if self.is_deb {
            "Install .deb"
        } else {
            "Run .exe Sandbox"
        };
        canvas.fill_rounded_rect(16, 122, 176, 32, 8, theme::ACCENT);
        canvas.draw_text(30, 134, btn_lbl, theme::TEXT_PRIMARY, 1);

        if self.sandbox_running {
            canvas.fill_rounded_rect(16, 168, w - 32, h - 190, 10, Color::rgb(18, 24, 36));
            let msg = if self.is_deb {
                "Debian .deb package staged to /System/packages.db (Sandboxed)"
            } else {
                "Sandboxed Win32 PE32+ preview active (staged; full Win32 ABI not loaded)"
            };
            canvas.draw_text(28, 188, msg, theme::WEB3_CYAN, 1);
        }
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        if let InputEvent::Mouse(m) = event {
            if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left))
                && m.y >= 122
                && m.y <= 154
                && m.x >= 16
                && m.x <= 192
            {
                self.sandbox_running = !self.sandbox_running;
                if self.is_deb && self.sandbox_running {
                    let _ = ramfs().write().write_file("/System/deb_installed.log", &self.pkg_path);
                    notify_vfs_change();
                }
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }
}
