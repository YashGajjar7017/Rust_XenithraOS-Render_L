use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use ai_policy::ACTIVE_HINTS;
use compositor::color::{theme, Color};
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::manager::{ShellAction, ShellOverlay, WindowSummary, TASKBAR_HEIGHT};

struct AppCatalogEntry {
    id: &'static str,
    name: &'static str,
    accent: Color,
}

const CATALOG: [AppCatalogEntry; 4] = [
    AppCatalogEntry {
        id: "explorer",
        name: "File Explorer",
        accent: Color::rgb(250, 198, 72),
    },
    AppCatalogEntry {
        id: "monitor",
        name: "AI Monitor",
        accent: Color::rgb(76, 175, 255),
    },
    AppCatalogEntry {
        id: "notepad",
        name: "Notepad",
        accent: Color::rgb(138, 180, 248),
    },
    AppCatalogEntry {
        id: "settings",
        name: "Settings",
        accent: Color::rgb(110, 212, 178),
    },
];

/// Windows 11-inspired centered bottom Taskbar + Start Menu launcher.
pub struct TaskbarShell {
    pub start_open: bool,
    pub search_query: String,
    pub uptime_secs: u64,
    last_rendered_sec: u64,
}

impl TaskbarShell {
    pub const fn new() -> Self {
        Self {
            start_open: false,
            search_query: String::new(),
            uptime_secs: 0,
            last_rendered_sec: 0,
        }
    }

    fn start_menu_rect(screen_w: i32, screen_h: i32) -> Rect {
        let w = 420;
        let h = 340;
        Rect::new((screen_w - w) / 2, screen_h - TASKBAR_HEIGHT - h - 10, w, h)
    }

    fn centered_strip_x(screen_w: i32, item_count: usize) -> i32 {
        let total_w = (item_count as i32) * 44;
        (screen_w - total_w) / 2
    }

    fn filtered_apps(&self) -> Vec<&'static AppCatalogEntry> {
        let q = self.search_query.to_ascii_lowercase();
        CATALOG
            .iter()
            .filter(|a| q.is_empty() || a.name.to_ascii_lowercase().contains(&q))
            .collect()
    }
}

impl ShellOverlay for TaskbarShell {
    fn tick(&mut self, uptime_secs: u64) -> bool {
        self.uptime_secs = uptime_secs;
        if uptime_secs != self.last_rendered_sec {
            self.last_rendered_sec = uptime_secs;
            return true;
        }
        false
    }

    fn render(&mut self, fb: &mut DoubleBufferedFb, windows: &[WindowSummary]) {
        let sw = fb.width as i32;
        let sh = fb.height as i32;
        let bar = Rect::new(0, sh - TASKBAR_HEIGHT, sw, TASKBAR_HEIGHT);

        // Translucent acrylic taskbar
        fb.draw_acrylic_rect(bar, 0, theme::TASKBAR_GLASS);
        fb.fill_rect(Rect::new(0, sh - TASKBAR_HEIGHT, sw, 1), Color::argb(90, 255, 255, 255));

        // Centered Start + pinned + active window buttons
        let total_items = 1 + CATALOG.len() + windows.len();
        let mut bx = Self::centered_strip_x(sw, total_items);
        let by = sh - TASKBAR_HEIGHT + 6;

        // Start button (4-pane Windows 11 style grid)
        let start_r = Rect::new(bx, by, 36, 36);
        if self.start_open {
            fb.fill_rounded_rect(start_r, 6, Color::argb(80, 255, 255, 255));
        }
        let pane_c = theme::ACCENT;
        fb.fill_rect(Rect::new(bx + 10, by + 10, 7, 7), pane_c);
        fb.fill_rect(Rect::new(bx + 19, by + 10, 7, 7), pane_c);
        fb.fill_rect(Rect::new(bx + 10, by + 19, 7, 7), pane_c);
        fb.fill_rect(Rect::new(bx + 19, by + 19, 7, 7), pane_c);
        bx += 44;

        // Pinned apps
        for entry in &CATALOG {
            let r = Rect::new(bx, by, 36, 36);
            fb.fill_rounded_rect(r, 6, Color::argb(35, 255, 255, 255));
            fb.fill_rounded_rect(Rect::new(bx + 8, by + 8, 20, 20), 4, entry.accent);
            bx += 44;
        }

        // Open window indicators
        for w in windows {
            let r = Rect::new(bx, by, 36, 36);
            let bg = if w.focused {
                Color::argb(95, 255, 255, 255)
            } else {
                Color::argb(45, 255, 255, 255)
            };
            fb.fill_rounded_rect(r, 6, bg);
            let label = w.title.chars().next().unwrap_or('W');
            let mut buf = [0u8; 4];
            let s = label.encode_utf8(&mut buf);
            fb.draw_text(bx + 14, by + 14, s, theme::TEXT_PRIMARY, 1);

            // Bottom indicator pill
            let pill_w = if w.focused { 16 } else { 8 };
            let pill_c = if w.focused { theme::ACCENT } else { theme::TEXT_SECONDARY };
            fb.fill_rounded_rect(
                Rect::new(bx + (36 - pill_w) / 2, by + 32, pill_w, 3),
                1,
                pill_c,
            );
            bx += 44;
        }

        // System tray + AI policy status + live clock
        let hints = *ACTIVE_HINTS.read();
        let ai_dot = if hints.fallback_active {
            Color::rgb(240, 173, 78)
        } else {
            Color::rgb(72, 199, 142)
        };
        fb.fill_rounded_rect(Rect::new(sw - 160, by + 14, 8, 8), 4, ai_dot);
        fb.draw_text(
            sw - 146,
            by + 14,
            if hints.fallback_active { "AI:FB" } else { "AI:ON" },
            theme::TEXT_SECONDARY,
            1,
        );

        let hrs = (self.uptime_secs / 3600) % 24;
        let mins = (self.uptime_secs / 60) % 60;
        let secs = self.uptime_secs % 60;
        let clock = format!("{:02}:{:02}:{:02}", hrs, mins, secs);
        fb.draw_text(sw - 80, by + 14, &clock, theme::TEXT_PRIMARY, 1);

        // Start Menu popup
        if self.start_open {
            let menu = Self::start_menu_rect(sw, sh);
            fb.draw_soft_shadow(menu, 12);
            fb.draw_acrylic_rect(menu, 12, theme::START_MENU_GLASS);
            fb.draw_rect_outline(menu, theme::WINDOW_BORDER_UNFOCUSED);

            // Search bar
            let search_r = Rect::new(menu.x + 20, menu.y + 20, menu.w - 40, 32);
            fb.fill_rounded_rect(search_r, 8, Color::rgb(20, 22, 30));
            fb.draw_rect_outline(search_r, theme::ACCENT);
            if self.search_query.is_empty() {
                fb.draw_text(
                    search_r.x + 12,
                    search_r.y + 12,
                    "Type to search apps...",
                    theme::TEXT_MUTED,
                    1,
                );
            } else {
                fb.draw_text(
                    search_r.x + 12,
                    search_r.y + 12,
                    &self.search_query,
                    theme::TEXT_PRIMARY,
                    1,
                );
            }

            fb.draw_text(menu.x + 22, menu.y + 68, "Pinned Apps", theme::TEXT_SECONDARY, 1);

            let apps = self.filtered_apps();
            for (idx, app) in apps.iter().enumerate() {
                let col = (idx % 3) as i32;
                let row = (idx / 3) as i32;
                let tile = Rect::new(menu.x + 24 + col * 126, menu.y + 94 + row * 96, 114, 82);
                fb.fill_rounded_rect(tile, 8, Color::argb(45, 255, 255, 255));
                fb.fill_rounded_rect(Rect::new(tile.x + 39, tile.y + 14, 36, 36), 8, app.accent);
                fb.draw_text(tile.x + 8, tile.y + 60, app.name, theme::TEXT_PRIMARY, 1);
            }
        }
    }

    fn handle_event(
        &mut self,
        event: &InputEvent,
        screen_w: i32,
        screen_h: i32,
        windows: &[WindowSummary],
    ) -> ShellAction {
        match event {
            InputEvent::Key(k) if self.start_open && k.pressed => {
                if k.scancode == 0x01 {
                    // Escape closes Start Menu
                    self.start_open = false;
                    self.search_query.clear();
                    return ShellAction::Consumed;
                }
                if k.scancode == 0x0E {
                    self.search_query.pop();
                    return ShellAction::Consumed;
                }
                if k.scancode == 0x1C {
                    if let Some(first) = self.filtered_apps().first() {
                        let id = first.id;
                        self.start_open = false;
                        self.search_query.clear();
                        return ShellAction::LaunchApp(id);
                    }
                }
                if let Some(ch) = k.ascii {
                    if !ch.is_control() && self.search_query.len() < 24 {
                        self.search_query.push(ch);
                        return ShellAction::Consumed;
                    }
                }
                ShellAction::Consumed
            }
            InputEvent::Mouse(m) => {
                if !matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
                    return ShellAction::None;
                }

                // Start Menu hit-test if open
                if self.start_open {
                    let menu = Self::start_menu_rect(screen_w, screen_h);
                    if menu.contains(m.x, m.y) {
                        let apps = self.filtered_apps();
                        for (idx, app) in apps.iter().enumerate() {
                            let col = (idx % 3) as i32;
                            let row = (idx / 3) as i32;
                            let tile =
                                Rect::new(menu.x + 24 + col * 126, menu.y + 94 + row * 96, 114, 82);
                            if tile.contains(m.x, m.y) {
                                self.start_open = false;
                                self.search_query.clear();
                                return ShellAction::LaunchApp(app.id);
                            }
                        }
                        return ShellAction::Consumed;
                    }
                }

                // Taskbar hit-test
                if m.y >= screen_h - TASKBAR_HEIGHT {
                    let total_items = 1 + CATALOG.len() + windows.len();
                    let mut bx = Self::centered_strip_x(screen_w, total_items);
                    let by = screen_h - TASKBAR_HEIGHT + 6;

                    if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                        self.start_open = !self.start_open;
                        return ShellAction::Consumed;
                    }
                    bx += 44;

                    for entry in &CATALOG {
                        if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                            self.start_open = false;
                            return ShellAction::LaunchApp(entry.id);
                        }
                        bx += 44;
                    }

                    for w in windows {
                        if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                            self.start_open = false;
                            return ShellAction::FocusOrToggleWindow(w.id);
                        }
                        bx += 44;
                    }
                    return ShellAction::Consumed;
                }

                if self.start_open {
                    self.start_open = false;
                    self.search_query.clear();
                    return ShellAction::Consumed;
                }
                ShellAction::None
            }
            _ => ShellAction::None,
        }
    }
}
