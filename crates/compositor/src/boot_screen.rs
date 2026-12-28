//! Zero-allocation Windows-style Blue Boot Loading Screen.
//! Draws directly to the Limine linear framebuffer before heap or drivers are ready.

use crate::font::{glyph, FONT_W};

/// Direct linear framebuffer handle used during early boot before `DoubleBufferedFb`.
pub struct EarlyBootScreen {
    fb_ptr: *mut u32,
    width: usize,
    height: usize,
    pitch_pixels: usize,
}

impl EarlyBootScreen {
    /// # Safety
    /// `fb_ptr` must point to a valid mapped 32-bpp linear framebuffer.
    pub unsafe fn new(fb_ptr: *mut u32, width: usize, height: usize, pitch_bytes: usize) -> Self {
        Self {
            fb_ptr,
            width,
            height,
            pitch_pixels: pitch_bytes / 4,
        }
    }

    #[inline(always)]
    fn put_px(&self, x: usize, y: usize, color: u32) {
        if x < self.width && y < self.height {
            // SAFETY: Bounds checked against `width` and `height` within `pitch_pixels`.
            unsafe {
                self.fb_ptr.add(y * self.pitch_pixels + x).write_volatile(color);
            }
        }
    }

    fn fill_rect(&self, x0: usize, y0: usize, w: usize, h: usize, color: u32) {
        let x1 = (x0 + w).min(self.width);
        let y1 = (y0 + h).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                self.put_px(x, y, color);
            }
        }
    }

    fn draw_text(&self, x: usize, y: usize, text: &str, color: u32, scale: usize) {
        let mut cx = x;
        for ch in text.chars() {
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..FONT_W {
                    if (bits & (0x80 >> col)) != 0 {
                        self.fill_rect(cx + col * scale, y + row * scale, scale, scale, color);
                    }
                }
            }
            cx += FONT_W * scale;
        }
    }

    /// Renders the blue Windows-style boot background and centered XenithraOS Prism logo.
    pub fn draw_backdrop(&self) {
        for y in 0..self.height {
            let t = (y * 255) / self.height.max(1);
            let r = (8 + (t * 8) / 255) as u32;
            let g = (42 + (t * 48) / 255) as u32;
            let b = (118 + (t * 68) / 255) as u32;
            let col = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            for x in 0..self.width {
                self.put_px(x, y, col);
            }
        }

        // Centered 4-pane XenithraOS Prism logo
        let cx = self.width / 2;
        let cy = self.height / 2 - 70;
        let pane = 34;
        let gap = 6;
        self.fill_rect(cx - pane - gap / 2, cy - pane - gap / 2, pane, pane, 0xFF4CA6FF);
        self.fill_rect(cx + gap / 2, cy - pane - gap / 2, pane, pane, 0xFF38E0D2);
        self.fill_rect(cx - pane - gap / 2, cy + gap / 2, pane, pane, 0xFF9A6CFF);
        self.fill_rect(cx + gap / 2, cy + gap / 2, pane, pane, 0xFF64B5FF);

        let title = "XenithraOS";
        let tw = title.len() * FONT_W * 2;
        self.draw_text(cx - tw / 2, cy + 54, title, 0xFFF4F8FF, 2);
    }

    /// Updates the boot progress bar (0..=100) and driver loading status text.
    pub fn update_progress(&self, pct: usize, status: &str) {
        let cx = self.width / 2;
        let bar_w = 340;
        let bar_h = 10;
        let bx = cx.saturating_sub(bar_w / 2);
        let by = self.height / 2 + 34;

        // Clear status line region
        self.fill_rect(cx.saturating_sub(240), by + 22, 480, 24, 0xFF0C3E92);

        // Progress track & fill
        self.fill_rect(bx, by, bar_w, bar_h, 0xFF08275E);
        let fill_w = (bar_w * pct.min(100)) / 100;
        self.fill_rect(bx, by, fill_w, bar_h, 0xFF38E0D2);

        let sw = status.len() * FONT_W;
        self.draw_text(cx.saturating_sub(sw / 2), by + 26, status, 0xFFD8E8FF, 1);
    }
}
