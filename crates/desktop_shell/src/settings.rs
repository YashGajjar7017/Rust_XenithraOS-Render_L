use alloc::format;

use ai_policy::{AiModelProfile, ModelDownloadState, AI_ENGINE_CONFIG};
use compositor::color::{theme, Color, ThemeMode, ThemePalette, ACTIVE_THEME};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};

use crate::vfs::ramfs;

const PROFILES: [AiModelProfile; 4] = [
    AiModelProfile::BuiltinTiny,
    AiModelProfile::Local4B,
    AiModelProfile::Local7B,
    AiModelProfile::Local8B,
];

/// Settings, Local AI Engine & Cloud Update Manager.
pub struct SettingsApp {
    tick_accum: u32,
    cloud_status: &'static str,
    cloud_update_available: bool,
}

impl SettingsApp {
    pub const fn new() -> Self {
        Self {
            tick_accum: 0,
            cloud_status: "Cloud API: Up to date (v0.1.0-prism)",
            cloud_update_available: false,
        }
    }
}

impl WindowApp for SettingsApp {
    fn title(&self) -> &str {
        "Settings - AI & System"
    }

    fn app_id(&self) -> &'static str {
        "settings"
    }

    fn tick(&mut self) -> bool {
        let mut cfg = AI_ENGINE_CONFIG.write();
        match cfg.download_state {
            ModelDownloadState::Downloading { progress_pct } => {
                self.tick_accum += 1;
                if self.tick_accum % 3 == 0 {
                    let next = progress_pct.saturating_add(8);
                    if next >= 100 {
                        cfg.download_state = ModelDownloadState::Verifying;
                    } else {
                        cfg.download_state = ModelDownloadState::Downloading { progress_pct: next };
                    }
                    return true;
                }
            }
            ModelDownloadState::Verifying => {
                self.tick_accum += 1;
                if self.tick_accum % 10 == 0 {
                    cfg.download_state = ModelDownloadState::Active;
                    cfg.tokens_per_sec = cfg.selected_profile.estimated_tps();
                    let manifest = format!(
                        "Model: {}\nSize: {}\nExclusiveCompute: {}\nTransport: [STAGED_SIMULATED_DOWNLOAD]\n",
                        cfg.selected_profile.name(),
                        cfg.selected_profile.size_label(),
                        cfg.exclusive_ai_mode
                    );
                    let _ = ramfs().write().write_file("/System/ai_weights.bin", &manifest);
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, theme::WINDOW_BG);

        let cfg = *AI_ENGINE_CONFIG.read();

        // Header
        canvas.fill_rounded_rect(12, 10, w - 24, 38, 8, theme::WINDOW_SURFACE);
        canvas.draw_text(
            22,
            24,
            "Local AI Engine & Dedicated Compute Settings",
            theme::TEXT_PRIMARY,
            1,
        );

        // Model selection list
        canvas.draw_text(16, 60, "Select Pretrained Model Profile:", theme::TEXT_SECONDARY, 1);
        for (i, prof) in PROFILES.iter().enumerate() {
            let ry = 80 + (i as i32) * 34;
            let selected = *prof == cfg.selected_profile;
            let bg = if selected {
                theme::ACCENT.with_alpha(95)
            } else {
                Color::rgb(36, 40, 48)
            };
            canvas.fill_rounded_rect(14, ry, w - 28, 28, 6, bg);
            if selected {
                canvas.draw_rect_outline(14, ry, w - 28, 28, theme::ACCENT);
            }
            let line = format!("{}  [{}]", prof.name(), prof.size_label());
            canvas.draw_text(24, ry + 10, &line, theme::TEXT_PRIMARY, 1);
        }

        // Exclusive AI Compute toggle
        let toggle_y = 224;
        let toggle_bg = if cfg.exclusive_ai_mode {
            Color::rgb(34, 110, 82)
        } else {
            Color::rgb(46, 50, 62)
        };
        canvas.fill_rounded_rect(14, toggle_y, w - 28, 34, 6, toggle_bg);
        let toggle_label = if cfg.exclusive_ai_mode {
            "[ON] Exclusive AI Compute Mode (Max CPU Slice Priority)"
        } else {
            "[OFF] Exclusive AI Compute Mode (Balanced Desktop)"
        };
        canvas.draw_text(24, toggle_y + 13, toggle_label, theme::TEXT_PRIMARY, 1);

        // Download & Activate button + progress bar
        let btn_y = 268;
        let (btn_text, btn_col) = match cfg.download_state {
            ModelDownloadState::NotDownloaded => ("Download & Activate Model", theme::ACCENT),
            ModelDownloadState::Downloading { progress_pct } => {
                let _ = progress_pct;
                ("Downloading Model...", Color::rgb(64, 116, 180))
            }
            ModelDownloadState::Verifying => ("Verifying Weights...", Color::rgb(180, 140, 50)),
            ModelDownloadState::Active => ("Model Active (Click to Re-Stage)", Color::rgb(48, 152, 108)),
        };
        canvas.fill_rounded_rect(14, btn_y, 260, 32, 6, btn_col);
        canvas.draw_text(26, btn_y + 12, btn_text, theme::TEXT_PRIMARY, 1);

        // Progress bar
        if let ModelDownloadState::Downloading { progress_pct } = cfg.download_state {
            canvas.fill_rounded_rect(286, btn_y + 6, w - 304, 20, 4, Color::rgb(22, 24, 30));
            let fill_w = (((w - 304) as u32 * progress_pct as u32) / 100) as i32;
            canvas.fill_rounded_rect(286, btn_y + 6, fill_w.max(4), 20, 4, theme::ACCENT);
            let pct_str = format!("{}%", progress_pct);
            canvas.draw_text(294, btn_y + 12, &pct_str, theme::TEXT_PRIMARY, 1);
        } else {
            let info = format!(
                "Throughput: ~{} tok/s  |  Status: {:?}",
                cfg.tokens_per_sec, cfg.download_state
            );
            canvas.draw_text(16, btn_y + 44, &info, theme::TEXT_SECONDARY, 1);
        }

        // Cloud Update Engine Section
        let upd_y = 330;
        canvas.fill_rounded_rect(14, upd_y, w - 28, 40, 6, Color::rgb(34, 38, 48));
        canvas.draw_text(22, upd_y + 15, self.cloud_status, theme::WEB3_CYAN, 1);
        let upd_btn_lbl = if self.cloud_update_available {
            "Apply v0.2.0"
        } else {
            "Check Cloud"
        };
        canvas.fill_rounded_rect(w - 134, upd_y + 6, 112, 28, 5, theme::WEB3_VIOLET);
        canvas.draw_text(w - 122, upd_y + 16, upd_btn_lbl, theme::TEXT_PRIMARY, 1);

        // Hot-swappable Theme Service (Dark Fluent Glass / Light Mica)
        let pal = *ACTIVE_THEME.read();
        let th_y = 378;
        let th_lbl = match pal.mode {
            ThemeMode::DarkFluentGlass => "Theme: Dark Fluent Glass (Click to switch Light Mica)",
            ThemeMode::LightMica => "Theme: Light Mica (Click to switch Dark Fluent Glass)",
        };
        canvas.fill_rounded_rect(14, th_y, w - 28, 28, 6, pal.accent.with_alpha(130));
        canvas.draw_text(22, th_y + 10, th_lbl, theme::TEXT_PRIMARY, 1);
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        let InputEvent::Mouse(m) = event else {
            return AppAction::None;
        };
        if !matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left)) {
            return AppAction::None;
        }

        // Model selection rows
        for (i, prof) in PROFILES.iter().enumerate() {
            let ry = 80 + (i as i32) * 34;
            if Rect::new(14, ry, 500, 28).contains(m.x, m.y) {
                let mut cfg = AI_ENGINE_CONFIG.write();
                cfg.selected_profile = *prof;
                cfg.download_state = if *prof == AiModelProfile::BuiltinTiny {
                    ModelDownloadState::Active
                } else {
                    ModelDownloadState::NotDownloaded
                };
                cfg.tokens_per_sec = prof.estimated_tps();
                return AppAction::Redraw;
            }
        }

        // Exclusive AI Compute toggle
        if Rect::new(14, 224, 500, 34).contains(m.x, m.y) {
            let mut cfg = AI_ENGINE_CONFIG.write();
            cfg.exclusive_ai_mode = !cfg.exclusive_ai_mode;
            return AppAction::Redraw;
        }

        // Download & Activate button
        if Rect::new(14, 268, 260, 32).contains(m.x, m.y) {
            let mut cfg = AI_ENGINE_CONFIG.write();
            if cfg.selected_profile == AiModelProfile::BuiltinTiny {
                cfg.download_state = ModelDownloadState::Active;
            } else {
                cfg.download_state = ModelDownloadState::Downloading { progress_pct: 4 };
            }
            return AppAction::Redraw;
        }

        // Cloud Update Engine button
        if Rect::new(350, 330, 220, 40).contains(m.x, m.y) {
            if !self.cloud_update_available {
                self.cloud_update_available = true;
                self.cloud_status = "Cloud API: v0.2.0-prism ready [Staged]";
            } else {
                self.cloud_update_available = false;
                self.cloud_status = "Cloud API: Updated to v0.2.0-prism!";
                let _ = ramfs().write().write_file(
                    "/System/version.txt",
                    "XenithraOS 0.2.0-prism (Cloud API Synced)\n",
                );
            }
            return AppAction::Redraw;
        }

        // Hot-swappable Theme Service toggle
        if Rect::new(14, 378, 550, 28).contains(m.x, m.y) {
            let mut pal = ACTIVE_THEME.write();
            *pal = match pal.mode {
                ThemeMode::DarkFluentGlass => ThemePalette::light_mica(theme::WEB3_CYAN),
                ThemeMode::LightMica => ThemePalette::dark_fluent(theme::ACCENT),
            };
            return AppAction::Redraw;
        }

        AppAction::None
    }
}
