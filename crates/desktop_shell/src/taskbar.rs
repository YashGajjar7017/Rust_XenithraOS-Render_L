use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use ai_policy::ACTIVE_HINTS;
use compositor::color::{theme, Color};
use compositor::framebuffer::{DoubleBufferedFb, Rect};
use compositor::icons::{rasterize_icon, IconKind};
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::manager::{PowerAction, ShellAction, ShellOverlay, WindowSummary, TOPBAR_HEIGHT};

struct AppCatalogEntry {
    id: &'static str,
    name: &'static str,
    accent: Color,
}

const CATALOG: [AppCatalogEntry; 7] = [
    AppCatalogEntry {
        id: "browser",
        name: "Browser",
        accent: Color::rgb(66, 165, 245),
    },
    AppCatalogEntry {
        id: "terminal",
        name: "Terminal",
        accent: Color::rgb(34, 42, 56),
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

/// Ubuntu/GNOME Aurora + Apple Prism Shell:
/// - Top Menu Bar (28px): Workspace pills, centered Clock, right System/Power tray.
/// - Left Floating Vertical Glass Dock: Pinned RGBA app icons + 9-dot App Grid Launcher.
/// - Home/App Launcher + Power Menu (Sleep / Hibernate / Restart / Shutdown).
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

    fn left_dock_rect(screen_h: i32, item_count: usize) -> Rect {
        let h = (item_count as i32) * 44 + 20;
        let w = 52;
        let y = ((screen_h - h) / 2).max(TOPBAR_HEIGHT + 16);
        Rect::new(10, y, w, h)
    }

    fn start_menu_rect(screen_w: i32, screen_h: i32) -> Rect {
        let w = 480;
        let h = 400;
        Rect::new((screen_w - w) / 2, (screen_h - h) / 2, w, h)
    }

    fn power_menu_rect(screen_w: i32) -> Rect {
        Rect::new(screen_w - 188, TOPBAR_HEIGHT + 6, 176, 146)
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

        // 1. Top GNOME/Prism Bar (28px)
        let topbar = Rect::new(0, 0, sw, TOPBAR_HEIGHT);
        fb.draw_acrylic_rect(topbar, 0, Color::argb(215, 10, 14, 20));
        fb.fill_rect(Rect::new(0, TOPBAR_HEIGHT - 1, sw, 1), Color::argb(45, 255, 255, 255));

        // Left workspace pills (matching screenshot)
        fb.fill_rounded_rect(Rect::new(12, 10, 22, 8), 4, Color::rgb(235, 244, 255));
        fb.fill_rounded_rect(Rect::new(40, 10, 8, 8), 4, Color::argb(120, 200, 220, 240));

        // Centered Date / Time
        let hrs = (self.uptime_secs / 3600) % 24;
        let mins = (self.uptime_secs / 60) % 60;
        let secs = self.uptime_secs % 60;
        let clock = format!("XenithraOS   {:02}:{:02}:{:02}", hrs, mins, secs);
        fb.draw_text(sw / 2 - 80, 10, &clock, theme::TEXT_PRIMARY, 1);

        // Right System Tray + Power Button
        let hints = *ACTIVE_HINTS.read();
        let ai_lbl = if hints.exclusive_ai_mode { "AI:MAX" } else { "AI:ON" };
        fb.draw_text(sw - 172, 10, ai_lbl, Color::rgb(46, 232, 142), 1);
        fb.draw_text(sw - 110, 10, "NET", theme::TEXT_SECONDARY, 1);
        let pwr_btn = Rect::new(sw - 72, 4, 62, 20);
        fb.fill_rounded_rect(
            pwr_btn,
            6,
            if self.power_open { theme::CLOSE_HOVER } else { Color::argb(160, 200, 56, 62) },
        );
        fb.draw_text(sw - 62, 10, "Power", theme::TEXT_PRIMARY, 1);

        // 2. Left Floating Vertical Glass Dock (matching screenshot)
        let total_items = CATALOG.len() + 1; // 6 apps + 9-dot App Grid button
        let dock = Self::left_dock_rect(sh, total_items);
        fb.draw_soft_shadow(dock, 16);
        fb.draw_acrylic_rect(dock, 16, Color::argb(185, 16, 22, 32));
        fb.draw_rounded_outline(dock, 16, Color::argb(90, 160, 240, 200));

        let bx = dock.x + 8;
        let mut by = dock.y + 10;

        for entry in &CATALOG {
            let r = Rect::new(bx, by, 36, 36);
            fb.fill_rounded_rect(r, 9, Color::argb(35, 255, 255, 255));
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
                fb.fill_rounded_rect(Rect::new(dock.x + 2, by + 12, 3, 12), 1, Color::rgb(46, 232, 142));
            }
            by += 44;
        }

        // Bottom 9-dot App Grid / Home Launcher button
        let grid_r = Rect::new(bx, by, 36, 36);
        fb.fill_rounded_rect(
            grid_r,
            9,
            if self.start_open { Color::argb(110, 46, 232, 142) } else { Color::argb(45, 255, 255, 255) },
        );
        for gy in 0..3 {
            for gx in 0..3 {
                fb.fill_rect(Rect::new(bx + 9 + gx * 7, by + 9 + gy * 7, 4, 4), theme::TEXT_PRIMARY);
            }
        }

        // 3. Home / App Grid Launcher Popup (includes Sleep / Hibernate / Restart / Shutdown bar)
        if self.start_open {
            let menu = Self::start_menu_rect(sw, sh);
            fb.draw_soft_shadow(menu, 16);
            fb.draw_acrylic_rect(menu, 16, Color::argb(232, 16, 22, 34));
            fb.draw_rounded_outline(menu, 16, theme::PRISM_RIM);

            let search_r = Rect::new(menu.x + 20, menu.y + 18, menu.w - 40, 32);
            fb.fill_rounded_rect(search_r, 8, Color::rgb(12, 16, 24));
            fb.draw_rounded_outline(search_r, 8, Color::rgb(46, 232, 142));
            if self.search_query.is_empty() {
                fb.draw_text(search_r.x + 12, search_r.y + 12, "Search applications...", theme::TEXT_MUTED, 1);
            } else {
                fb.draw_text(search_r.x + 12, search_r.y + 12, &self.search_query, theme::TEXT_PRIMARY, 1);
            }

            let apps = self.filtered_apps();
            for (idx, app) in apps.iter().enumerate() {
                let col = (idx % 3) as i32;
                let row = (idx / 3) as i32;
                let tile = Rect::new(menu.x + 24 + col * 148, menu.y + 72 + row * 106, 134, 92);
                fb.fill_rounded_rect(tile, 10, Color::argb(40, 255, 255, 255));
                fb.fill_rounded_rect(Rect::new(tile.x + 49, tile.y + 16, 36, 36), 8, app.accent);
                fb.draw_text(tile.x + 12, tile.y + 66, app.name, theme::TEXT_PRIMARY, 1);
            }

            // Bottom Power Row on Home Launcher: Sleep | Hibernate | Restart | Shutdown
            let p_y = menu.bottom() - 48;
            let p_btns = [
                (menu.x + 20, "Sleep", Color::rgb(52, 112, 196)),
                (menu.x + 132, "Hibernate", Color::rgb(112, 78, 196)),
                (menu.x + 244, "Restart", Color::rgb(206, 138, 42)),
                (menu.x + 356, "Shutdown", theme::CLOSE_HOVER),
            ];
            for (px, lbl, col) in p_btns {
                fb.fill_rounded_rect(Rect::new(px, p_y, 102, 30), 8, col);
                fb.draw_text(px + 12, p_y + 11, lbl, theme::TEXT_PRIMARY, 1);
            }
        }

        // 4. Top-Right Power Menu Popup
        if self.power_open {
            let pmenu = Self::power_menu_rect(sw);
            fb.draw_soft_shadow(pmenu, 12);
            fb.draw_acrylic_rect(pmenu, 12, Color::argb(235, 16, 22, 34));
            fb.draw_rounded_outline(pmenu, 12, theme::PRISM_RIM);
            let items = [
                (0, "Sleep", Color::rgb(52, 112, 196)),
                (1, "Hibernate", Color::rgb(112, 78, 196)),
                (2, "Restart", Color::rgb(206, 138, 42)),
                (3, "Shutdown", theme::CLOSE_HOVER),
            ];
            for (idx, label, col) in items {
                let r = Rect::new(pmenu.x + 10, pmenu.y + 10 + idx * 32, pmenu.w - 20, 26);
                fb.fill_rounded_rect(r, 6, col.with_alpha(200));
                fb.draw_text(r.x + 14, r.y + 9, label, theme::TEXT_PRIMARY, 1);
            }
        }
    }

    fn handle_event(
        &mut self,
        event: &InputEvent,
        screen_w: i32,
        screen_h: i32,
        _windows: &[WindowSummary],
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

                // Top Bar Power button
                if Rect::new(screen_w - 72, 4, 62, 20).contains(m.x, m.y) {
                    self.power_open = !self.power_open;
                    self.start_open = false;
                    return ShellAction::Consumed;
                }

                // Top-Right Power Menu
                if self.power_open {
                    let pmenu = Self::power_menu_rect(screen_w);
                    if pmenu.contains(m.x, m.y) {
                        let idx = (m.y - (pmenu.y + 10)) / 32;
                        self.power_open = false;
                        return match idx {
                            0 => ShellAction::Power(PowerAction::Sleep),
                            1 => ShellAction::Power(PowerAction::Hibernate),
                            2 => ShellAction::Power(PowerAction::Restart),
                            3 => ShellAction::Power(PowerAction::Shutdown),
                            _ => ShellAction::Consumed,
                        };
                    }
                    self.power_open = false;
                }

                // Home / App Grid Launcher
                if self.start_open {
                    let menu = Self::start_menu_rect(screen_w, screen_h);
                    if menu.contains(m.x, m.y) {
                        let p_y = menu.bottom() - 48;
                        if m.y >= p_y && m.y <= p_y + 30 {
                            self.start_open = false;
                            if m.x < menu.x + 128 {
                                return ShellAction::Power(PowerAction::Sleep);
                            } else if m.x < menu.x + 240 {
                                return ShellAction::Power(PowerAction::Hibernate);
                            } else if m.x < menu.x + 352 {
                                return ShellAction::Power(PowerAction::Restart);
                            } else {
                                return ShellAction::Power(PowerAction::Shutdown);
                            }
                        }
                        let apps = self.filtered_apps();
                        for (idx, app) in apps.iter().enumerate() {
                            let col = (idx % 3) as i32;
                            let row = (idx / 3) as i32;
                            let tile =
                                Rect::new(menu.x + 24 + col * 148, menu.y + 72 + row * 106, 134, 92);
                            if tile.contains(m.x, m.y) {
                                self.start_open = false;
                                self.search_query.clear();
                                return ShellAction::LaunchApp(app.id);
                            }
                        }
                        return ShellAction::Consumed;
                    }
                }

                // Left Vertical Dock hit-test
                let total_items = CATALOG.len() + 1;
                let dock = Self::left_dock_rect(screen_h, total_items);
                if dock.contains(m.x, m.y) {
                    let bx = dock.x + 8;
                    let mut by = dock.y + 10;
                    for entry in &CATALOG {
                        if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                            self.start_open = false;
                            return ShellAction::LaunchApp(entry.id);
                        }
                        by += 44;
                    }
                    if Rect::new(bx, by, 36, 36).contains(m.x, m.y) {
                        self.start_open = !self.start_open;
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
