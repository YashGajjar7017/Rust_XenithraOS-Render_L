use alloc::format;

use ai_policy::{ACTIVE_HINTS, AI_ENGINE_CONFIG, TELEMETRY_RING};
use compositor::color::{theme, Color};
use compositor::framebuffer::Rect;
use compositor::input::{InputEvent, MouseButton, MouseEventKind};
use compositor::window::{AppAction, Canvas, WindowApp};
use svcmgr::manifest::ServiceState;
use svcmgr::SVCMGR;

/// System Monitor & AI Policy Dashboard window.
pub struct SystemMonitorApp {
    frame_history: [u32; 32],
    hist_idx: usize,
    tick_counter: u64,
}

impl SystemMonitorApp {
    pub const fn new() -> Self {
        Self {
            frame_history: [18; 32],
            hist_idx: 0,
            tick_counter: 0,
        }
    }
}

impl WindowApp for SystemMonitorApp {
    fn title(&self) -> &str {
        "System Monitor & AI Dashboard"
    }

    fn app_id(&self) -> &'static str {
        "monitor"
    }

    fn tick(&mut self) -> bool {
        self.tick_counter += 1;
        if self.tick_counter % 30 == 0 {
            let hints = *ACTIVE_HINTS.read();
            let bar_h = ((hints.last_inference_us / 4).clamp(6, 56)) as u32;
            self.frame_history[self.hist_idx] = bar_h;
            self.hist_idx = (self.hist_idx + 1) % self.frame_history.len();
            return true;
        }
        false
    }

    fn render(&mut self, canvas: &mut Canvas<'_>, _focused: bool) {
        let w = canvas.width();
        let h = canvas.height();
        canvas.fill_rect(0, 0, w, h, theme::WINDOW_BG);

        let hints = *ACTIVE_HINTS.read();
        let cfg = *AI_ENGINE_CONFIG.read();

        // Header badge
        canvas.fill_rounded_rect(12, 10, w - 24, 34, 6, theme::WINDOW_SURFACE);
        let mode_str = if hints.exclusive_ai_mode {
            "Mode: EXCLUSIVE DEDICATED AI COMPUTE"
        } else if hints.fallback_active {
            "Mode: DETERMINISTIC FALLBACK"
        } else {
            "Mode: AI-ASSISTED ADVISORY"
        };
        let mode_col = if hints.exclusive_ai_mode {
            Color::rgb(110, 212, 178)
        } else if hints.fallback_active {
            Color::rgb(240, 173, 78)
        } else {
            Color::rgb(72, 199, 142)
        };
        canvas.draw_text(22, 23, mode_str, mode_col, 1);

        // Live telemetry bar graph
        canvas.fill_rounded_rect(12, 54, w - 24, 86, 6, Color::rgb(24, 26, 32));
        canvas.draw_text(20, 62, "Telemetry Ring & Policy Latency", theme::TEXT_SECONDARY, 1);
        for i in 0..self.frame_history.len() {
            let idx = (self.hist_idx + i) % self.frame_history.len();
            let bh = self.frame_history[idx] as i32;
            let bx = 22 + (i as i32) * 10;
            if bx + 8 < w - 20 {
                canvas.fill_rect(bx, 132 - bh, 7, bh, theme::ACCENT);
            }
        }

        // Bounded AI Hints Readout
        let rows = [
            format!("Model: {} ({} tok/s)", cfg.selected_profile.name(), cfg.tokens_per_sec),
            format!("Epoch: {}  |  Inference: {} us", hints.policy_epoch, hints.last_inference_us),
            format!("Page-Cache Eviction Weight: {}", hints.page_cache_eviction_weight),
            format!("Slab Watermarks: {}% .. {}%", hints.slab_low_watermark_pct, hints.slab_high_watermark_pct),
            format!("Scheduler Slice Bias: {:+} ms", hints.scheduler_slice_bias_ms),
            format!("CPU Affinity Bias: {}%", hints.scheduler_affinity_bias),
            format!("Compositor Priority Boost: +{}", hints.compositor_priority_boost),
            format!("Telemetry Ring Pending: {}  |  Dropped: {}", TELEMETRY_RING.len(), TELEMETRY_RING.dropped_count()),
        ];
        let mut ry = 152;
        for line in &rows {
            canvas.draw_text(16, ry, line, theme::TEXT_PRIMARY, 1);
            ry += 16;
        }

        // svcmgr / svcctl supervised service graph readout
        let snap = SVCMGR.lock().snapshot();
        canvas.draw_text(16, ry + 6, "svcmgr Supervised Services (svcctl):", theme::WEB3_CYAN, 1);
        let mut sx = 16;
        let mut sy = ry + 22;
        for (name, st, restarts) in snap {
            let st_ch = match st {
                ServiceState::Ready => "OK",
                ServiceState::Starting => "..",
                ServiceState::Failed => "ERR",
                ServiceState::Stopped => "OFF",
            };
            let tag = format!("{}:{}({})", name, st_ch, restarts);
            canvas.draw_text(sx, sy, &tag, theme::TEXT_SECONDARY, 1);
            sx += 150;
            if sx + 140 > w {
                sx = 16;
                sy += 16;
            }
        }
    }

    fn handle_event(&mut self, event: &InputEvent) -> AppAction {
        if let InputEvent::Mouse(m) = event {
            if matches!(m.kind, MouseEventKind::ButtonDown(MouseButton::Left))
                && Rect::new(12, 10, 300, 34).contains(m.x, m.y)
            {
                return AppAction::Redraw;
            }
        }
        AppAction::None
    }
}
