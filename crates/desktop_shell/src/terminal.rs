use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use compositor::color::{theme, Color};
use compositor::input::InputEvent;
use compositor::window::{AppAction, Canvas, WindowApp};

pub type ExecFn = fn(&str) -> String;

/// Interactive Kernel Terminal inside the native framebuffer desktop.
pub struct NativeTerminalApp {
    history: Vec<String>,
    input: String,
    exec_fn: ExecFn,
}

impl NativeTerminalApp {
    pub fn new(exec_fn: ExecFn) -> Self {
        Self {
            history: vec![
                String::from("XenithraOS termd Shell  |  Type 'help' for commands"),
                String::from("Commands: ps, svcctl list, ls /, cat <path>, memstat, shutdown, reboot"),
            ],
            input: String::new(),
            exec_fn,
        }
    }
}

impl WindowApp for NativeTerminalApp {
    fn title(&self) -> &str {
        "Terminal (termd)"
    }

    fn app_id(&self) -> &'static str {
        "terminal"
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, Color::argb(215, 8, 12, 20));

        let max_lines = ((h - 42) / 14).max(1) as usize;
        let start = self.history.len().saturating_sub(max_lines);
        let mut y = 10;
        for line in &self.history[start..] {
            canvas.draw_text(12, y, line, Color::rgb(168, 244, 198), 1);
            y += 14;
        }

        canvas.fill_rect(0, h - 28, w, 28, Color::argb(200, 14, 18, 28));
        let prompt = format!("xenithra$ {}_", self.input);
        canvas.draw_text(12, h - 19, &prompt, theme::WEB3_CYAN, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        let InputEvent::Key(k) = event else {
            return AppAction::None;
        };
        if !k.pressed {
            return AppAction::None;
        }
        if k.scancode == 0x0E {
            self.input.pop();
            return AppAction::Redraw;
        }
        if k.scancode == 0x1C {
            let cmd = self.input.clone();
            self.input.clear();
            self.history.push(format!("xenithra$ {}", cmd));
            if cmd.trim() == "clear" {
                self.history.clear();
            } else {
                let out = (self.exec_fn)(&cmd);
                for l in out.lines() {
                    self.history.push(String::from(l));
                }
            }
            return AppAction::Redraw;
        }
        if let Some(ch) = k.ascii {
            if !ch.is_control() && self.input.len() < 64 {
                self.input.push(ch);
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }
}
