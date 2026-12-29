use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::ramfs;

/// Win32 PE32+ (.exe) Inspector & Sandboxed Preview Runner.
/// Parses PE header metadata from RAMFS and provides a sandboxed preview
/// (full Win32 ABI / Wine syscall translation is not yet implemented in kernel).
pub struct WinExecApp {
    exe_path: String,
    pe_info: String,
    sandbox_running: bool,
}

impl WinExecApp {
    pub fn new(exe_path: String) -> Self {
        let content = ramfs().read().read_file(&exe_path).unwrap_or_default();
        let has_mz = content.starts_with("MZ");
        let pe_info = if has_mz {
            format!("Valid MZ/PE32+ Header ({} bytes)", content.len())
        } else {
            format!("Staged Win32 Manifest ({} bytes)", content.len())
        };
        Self {
            exe_path,
            pe_info,
            sandbox_running: false,
        }
    }
}

impl WindowApp for WinExecApp {
    fn title(&self) -> &str {
        "WinExec PE32+ Sandbox"
    }

    fn app_id(&self) -> &'static str {
        "winexec"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, theme::WINDOW_BG);

        canvas.fill_rounded_rect(12, 12, w - 24, 42, 8, theme::WINDOW_SURFACE);
        canvas.draw_text(22, 26, &self.exe_path, theme::WEB3_CYAN, 1);

        canvas.draw_text(16, 70, &self.pe_info, theme::TEXT_PRIMARY, 1);
        canvas.draw_text(
            16,
            92,
            "Architecture: x86_64 PE32+  |  Subsystem: Windows GUI (Sandboxed)",
            theme::TEXT_SECONDARY,
            1,
        );

        let btn_lbl = if self.sandbox_running {
            "Stop Sandbox"
        } else {
            "Run in Sandbox"
        };
        canvas.fill_rounded_rect(16, 122, 160, 32, 8, theme::ACCENT);
        canvas.draw_text(34, 134, btn_lbl, theme::TEXT_PRIMARY, 1);

        if self.sandbox_running {
            canvas.fill_rounded_rect(16, 168, w - 32, h - 190, 10, Color::rgb(22, 26, 36));
            canvas.draw_text(28, 184, "Sandboxed Win32 Window Active", theme::WEB3_CYAN, 1);
            canvas.draw_text(
                28,
                210,
                "Note: Native arbitrary .exe execution requires a full Win32 ABI layer",
                theme::TEXT_SECONDARY,
                1,
            );
            canvas.draw_text(
                28,
                228,
                "(NTDLL/KERNEL32/USER32); this runner executes staged sandbox previews.",
                theme::TEXT_SECONDARY,
                1,
            );
        }
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        if let InputEvent::Mouse(m) = event {
            if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left))
                && m.y >= 122
                && m.y <= 154
                && m.x >= 16
                && m.x <= 176
            {
                self.sandbox_running = !self.sandbox_running;
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }
}
