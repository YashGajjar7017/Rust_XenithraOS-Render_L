use alloc::format;
use alloc::string::String;

use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::ramfs;

/// Built-in Notepad / Text Editor wired to RAMFS.
pub struct NotepadApp {
    file_path: Option<String>,
    content: String,
    dirty: bool,
    status: String,
}

impl NotepadApp {
    pub fn new(file_path: Option<String>) -> Self {
        let content = if let Some(ref p) = file_path {
            ramfs().read().read_file(p).unwrap_or_default()
        } else {
            String::from("Untitled XenithraOS Note\nStart typing...\n")
        };
        Self {
            file_path,
            content,
            dirty: false,
            status: String::from("Ready"),
        }
    }
}

impl WindowApp for NotepadApp {
    fn title(&self) -> &str {
        "Notepad"
    }

    fn app_id(&self) -> &'static str {
        "notepad"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, Color::argb(95, 16, 20, 32));

        // Header bar
        canvas.fill_rect(0, 0, w, 32, theme::WINDOW_SURFACE);
        canvas.fill_rounded_rect(8, 4, 52, 24, 5, theme::ACCENT);
        canvas.draw_text(18, 12, "Save", theme::TEXT_PRIMARY, 1);

        let path_label = self.file_path.as_deref().unwrap_or("/Desktop/untitled.txt");
        let hdr = if self.dirty {
            format!("{} *", path_label)
        } else {
            String::from(path_label)
        };
        canvas.draw_text(72, 12, &hdr, theme::TEXT_SECONDARY, 1);

        // Text lines
        let mut y = 42;
        for line in self.content.split('\n') {
            if y > h - 32 {
                break;
            }
            canvas.draw_text(12, y, line, theme::TEXT_PRIMARY, 1);
            y += 14;
        }

        // Status bar
        canvas.fill_rect(0, h - 22, w, 22, Color::rgb(20, 22, 28));
        canvas.draw_text(8, h - 15, &self.status, theme::TEXT_SECONDARY, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        match event {
            InputEvent::Mouse(m) if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) => {
                if Rect::new(8, 4, 52, 24).contains(m.x, m.y) {
                    let target = self
                        .file_path
                        .clone()
                        .unwrap_or_else(|| String::from("/Desktop/untitled.txt"));
                    match ramfs().write().write_file(&target, &self.content) {
                        Ok(()) => {
                            self.file_path = Some(target);
                            self.dirty = false;
                            self.status = String::from("Saved to RAMFS");
                        }
                        Err(e) => self.status = String::from(e),
                    }
                    return AppAction::Redraw;
                }
                AppAction::None
            }
            InputEvent::Key(k) if k.pressed => {
                if k.scancode == 0x0E {
                    self.content.pop();
                    self.dirty = true;
                    return AppAction::Redraw;
                }
                if k.scancode == 0x1C {
                    self.content.push('\n');
                    self.dirty = true;
                    return AppAction::Redraw;
                }
                if let Some(ch) = k.ascii {
                    if !ch.is_control() {
                        self.content.push(ch);
                        self.dirty = true;
                        return AppAction::Redraw;
                    }
                }
                AppAction::None
            }
            _ => AppAction::None,
        }
    }
}
