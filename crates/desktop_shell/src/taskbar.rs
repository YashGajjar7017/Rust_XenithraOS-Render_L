use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use ai_policy::ACTIVE_HINTS;
use compositor::color::{theme, Color};
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::icons::{rasterize_icon, IconKind};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::manager::{
    PowerAction, ShellAction, ShellOverlay, WindowSummary, TASKBAR_HEIGHT, TOPBAR_HEIGHT,
};

struct AppCatalogEntry {
    id: &'static str,
    name: &'static str,
    accent: Color,
}

const CATALOG: [AppCatalogEntry; 6] = [
    AppCatalogEntry {
        id: "browser",
        name: "Browser",
        accent: Color::rgb(66, 165, 245),
    },
    AppCatalogEntry {
        id: "explorer",
        name: "File Explorer",
        accent: Color::rgb(250, 198, 72),
    },
    AppCatalogEntry {
        id: "monitor",
        name: "AI Monitor",
        accent: theme::WEB3_CYAN,
    },
    AppCatalogEntry {
        id: "notepad",
        name: "Notepad",
        accent: Color::rgb(138, 180, 248),
    },
    AppCatalogEntry {
        id: "packages",
        name: "VulenRT",
        accent: theme::WEB3_VIOLET,
    },
    AppCatalogEntry {
        id: "settings",
        name: "Settings",
        accent: Color::rgb(110, 212, 178),
    },
];

/// Hybrid Apple-Prism Top Bar + Floating Glass Dock + Windows Start/Power Launcher.
pub struct TaskbarShell {
    pub start_open: bool,
    pub power_open: bool,
    pub search_query: String,
    pub uptime_secs: u64,
    last_rendered_sec: u64,
}

impl TaskbarShell {
    pub const fn new() -> Self {
        Self {
            start_open: false,
            power_open: false,
            search_query: String::new(),
            uptime_secs: 0,
            last_rendered_sec: 0,
        }
    }

    fn start_menu_rect(screen_w: i32, screen_h: i32) -> Rect {
        let w = 440;
        let h = 360;
        Rect::new((screen_w - w) / 2, screen_h - TASKBAR_HEIGHT - h - 14, w, h)
    }

    fn power_menu_rect(screen_w: i32, screen_h: i32) -> Rect {
        let w = 176;
        let h = 114;
        Rect::new((screen_w + 180) / 2, screen_h - TASKBAR_HEIGHT - h - 14, w, h)
    }

    fn dock_rect(screen_w: i32, screen_h: i32, item_count: usize) -> Rect {
        let w = (item_count as i32) * 44 + 24;
        let h = 50;
        Rect::new((screen_w - w) / 2, screen_h - h - 8, w, h)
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

        // 1. Apple-Prism Translucent Top Menu Bar
        let topbar = Rect::new(0, 0, sw, TOPBAR_HEIGHT);
        fb.draw_acrylic_rect(topbar, 0, theme::PRISM_TOPBAR_GLASS);
        fb.fill_rect(Rect::new(0, TOPBAR_HEIGHT - 1, sw, 1), Color::argb(60, 255, 255, 255));
        fb.draw_text(14, 9, "XenithraOS Prism", theme::WEB3_CYAN, 1);

        let focused_title = windows
            .iter()
            .find(|w| w.focused)
            .map(|w| w.title.as_str())
            .unwrap_or("Desktop");
        fb.draw_text(165, 9, focused_title, theme::TEXT_PRIMARY, 1);

        let hints = *ACTIVE_HINTS.read();
        let ai_badge = if hints.exclusive_ai_mode {
            "AI:EXCLUSIVE"
        } else if hints.fallback_active {
            "AI:FALLBACK"
        } else {
            "AI:ACTIVE"
        };
        fb.draw_text(sw - 200, 9, ai_badge, theme::WEB3_CYAN, 1);

        let hrs = (self.uptime_secs / 3600) % 24;
        let mins = (self.uptime_secs / 60) % 60;
        let secs = self.uptime_secs % 60;
        let clock = format!("{:02}:{:02}:{:02}", hrs, mins, secs);
        fb.draw_text(sw - 80, 9, &clock, theme::TEXT_PRIMARY, 1);

        // 2. Floating Glassy Apple-Prism Dock
        let total_items = 1 + CATALOG.len() + windows.len() + 1; // Start + Pinned + Windows + Power
        let dock = Self::dock_rect(sw, sh, total_items);
        fb.draw_soft_shadow(dock, 16);
        fb.draw_acrylic_rect(dock, 16, theme::PRISM_DOCK_GLASS);
        fb.draw_rounded_outline(dock, 16, theme::PRISM_RIM);

        let mut bx = dock.x + 12;
        let by = dock.y + 7;

        // Start / Launcher button
        let start_r = Rect::new(bx, by, 36, 36);
        if self.start_open {
            fb.fill_rounded_rect(start_r, 8, Color::argb(95, 255, 255, 255));
        }
        fb.fill_rect(Rect::new(bx + 10, by + 10, 7, 7), theme::ACCENT);
        fb.fill_rect(Rect::new(bx + 19, by + 10, 7, 7), theme::WEB3_CYAN);
        fb.fill_rect(Rect::new(bx + 10, by + 19, 7, 7), theme::WEB3_VIOLET);
        fb.fill_rect(Rect::new(bx + 19, by + 19, 7, 7), theme::ACCENT);
        bx += 44;

        // Docked quick-start apps (32x32 RGBA vector-rasterized icons)
        for entry in &CATALOG {
            let r = Rect::new(bx, by, 36, 36);
            fb.fill_rounded_rect(r, 9, Color::argb(42, 255, 255, 255));
            let kind = match entry.id {
                "browser" => IconKind::Browser,
                "explorer" => IconKind::Explorer,
                "monitor" => IconKind::Monitor,
                "notepad" => IconKind::Notepad,
                "packages" => IconKind::Packages,
                _ => IconKind::Settings,
            };
            let rgba = rasterize_icon(kind);
            fb.draw_rgba_icon(bx + 2, by + 2, &rgba);
            if windows.iter().any(|w| w.app_id == entry.id) {
                fb.fill_rounded_rect(Rect::new(bx + 15, by + 35, 6, 3), 1, theme::WEB3_CYAN);
            }
            bx += 44;
        }

        // Active window pills
        for w in windows {
            let r = Rect::new(bx, by, 36, 36);
            let bg = if w.focused {
                Color::argb(95, 255, 255, 255)
            } else {
                Color::argb(45, 255, 255, 255)
            };
            fb.fill_rounded_rect(r, 8, bg);
            let label = w.title.chars().next().unwrap_or('W');
            let mut buf = [0u8; 4];
            let s = label.encode_utf8(&mut buf);
            fb.draw_text(bx + 14, by + 14, s, theme::TEXT_PRIMARY, 1);
            let pill_w = if w.focused { 16 } else { 8 };
            fb.fill_rounded_rect(
                Rect::new(bx + (36 - pill_w) / 2, by + 32, pill_w, 3),
                1,
                if w.focused { theme::WEB3_CYAN } else { theme::TEXT_SECONDARY },
            );
            bx += 44;
        }

        // Power button in Dock
        let pwr_r = Rect::new(bx, by, 36, 36);
        fb.fill_rounded_rect(
            pwr_r,
            8,
            if self.power_open {
                theme::CLOSE_HOVER
            } else {
                Color::argb(140, 200, 56, 62)
            },
        );
        fb.draw_text(bx + 14, by + 14, "P", theme::TEXT_PRIMARY, 1);

        // 3. Start Menu Popup
        if self.start_open {
            let menu = Self::start_menu_rect(sw, sh);
            fb.draw_soft_shadow(menu, 14);
            fb.draw_acrylic_rect(menu, 14, theme::START_MENU_GLASS);
            fb.draw_rounded_outline(menu, 14, theme::PRISM_RIM);

            let search_r = Rect::new(menu.x + 20, menu.y + 18, menu.w - 40, 32);
            fb.fill_rounded_rect(search_r, 8, Color::rgb(18, 20, 28));
            fb.draw_rect_outline(search_r, theme::WEB3_CYAN);
            if self.search_query.is_empty() {
                fb.draw_text(
                    search_r.x + 12,
                    search_r.y + 12,
                    "Search apps, packages, settings...",
                    theme::TEXT_MUTED,
                    1,
                );
            } else {
                fb.draw_text(search_r.x + 12, search_r.y + 12, &self.search_query, theme::TEXT_PRIMARY, 1);
            }

            fb.draw_text(menu.x + 22, menu.y + 64, "All Applications", theme::TEXT_SECONDARY, 1);

            let apps = self.filtered_apps();
            for (idx, app) in apps.iter().enumerate() {
                let col = (idx % 3) as i32;
                let row = (idx / 3) as i32;
                let tile = Rect::new(menu.x + 24 + col * 132, menu.y + 88 + row * 96, 120, 82);
                fb.fill_rounded_rect(tile, 8, Color::argb(45, 255, 255, 255));
                fb.fill_rounded_rect(Rect::new(tile.x + 42, tile.y + 14, 36, 36), 8, app.accent);
                fb.draw_text(tile.x + 8, tile.y + 60, app.name, theme::TEXT_PRIMARY, 1);
            }
        }

        // 4. Power Menu Popup (Sleep / Restart / Shutdown)
        if self.power_open {
            let pmenu = Self::power_menu_rect(sw, sh);
            fb.draw_soft_shadow(pmenu, 10);
            fb.draw_acrylic_rect(pmenu, 10, theme::START_MENU_GLASS);
            fb.draw_rounded_outline(pmenu, 10, theme::PRISM_RIM);
            let items = [
                (0, "Sleep", Color::rgb(64, 132, 220)),
                (1, "Restart", Color::rgb(214, 148, 52)),
                (2, "Shutdown", theme::CLOSE_HOVER),
            ];
            for (idx, label, col) in items {
                let r = Rect::new(pmenu.x + 10, pmenu.y + 10 + idx * 32, pmenu.w - 20, 26);
                fb.fill_rounded_rect(r, 6, col.with_alpha(180));
                fb.draw_text(r.x + 14, r.y + 9, label, theme::TEXT_PRIMARY, 1);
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

                if self.power_open {
                    let pmenu = Self::power_menu_rect(screen_w, screen_h);
                    if pmenu.contains(m.x, m.y) {
                        let idx = (m.y - (pmenu.y + 10)) / 32;
                        self.power_open = false;
                        return match idx {
                            0 => ShellAction::Power(PowerAction::Sleep),
                            1 => ShellAction::Power(PowerAction::Restart),
                            2 => ShellAction::Power(PowerAction::Shutdown),
                            _ => ShellAction::Consumed,
                        };
                    }
                    self.power_open = false;
                }

                if self.start_open {
                    let menu = Self::start_menu_rect(screen_w, screen_h);
                    if menu.contains(m.x, m.y) {
                        let apps = self.filtered_apps();
                        for (idx, app) in apps.iter().enumerate() {
                            let col = (idx % 3) as i32;
                            let row = (idx / 3) as i32;
                            let tile =
                                Rect::new(menu.x + 24 + col * 132, menu.y + 88 + row * 96, 120, 82);
                            if tile.contains(m.x, m.y) {
                                self.start_open = false;
                                self.search_query.clear();
                                return ShellAction::LaunchApp(app.id);
                            }
                        }
                        return ShellAction::Consumed;
                    }
                }

                // Dock hit-test
                let total_items = 1 + CATALOG.len() + windows.len() + 1;
                let dock = Self::dock_rect(screen_w, screen_h, total_items);
                if dock.contains(m.x, m.y) {
                    let mut bx = dock.x + 12;
                    let by = dock.y + 7;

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

                    if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                        self.start_open = false;
                        self.power_open = !self.power_open;
                        return ShellAction::Consumed;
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
