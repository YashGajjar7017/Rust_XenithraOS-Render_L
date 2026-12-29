use alloc::vec;
use alloc::vec::Vec;
use core::ptr;

use ai_policy::{TelemetryEventKind, TelemetrySample, TELEMETRY_RING};

use crate::color::Color;
use crate::font::{glyph, FONT_W};

/// Axis-aligned integer rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn right(self) -> i32 {
        self.x + self.w
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub const fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 > x0 && y1 > y0 {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        } else {
            None
        }
    }
}

const MAX_DIRTY_RECTS: usize = 32;

/// Tracks dirty rectangles between frames to minimize front-buffer MMIO writes.
pub struct DirtyRectTracker {
    rects: Vec<Rect>,
    full_screen: bool,
    screen_w: i32,
    screen_h: i32,
}

impl DirtyRectTracker {
    pub fn new(screen_w: i32, screen_h: i32) -> Self {
        Self {
            rects: Vec::with_capacity(MAX_DIRTY_RECTS),
            full_screen: true,
            screen_w,
            screen_h,
        }
    }

    pub fn mark_full(&mut self) {
        self.full_screen = true;
        self.rects.clear();
    }

    pub fn mark_rect(&mut self, r: Rect) {
        if self.full_screen {
            return;
        }
        let screen = Rect::new(0, 0, self.screen_w, self.screen_h);
        let Some(clipped) = r.intersect(screen) else {
            return;
        };
        if self.rects.len() >= MAX_DIRTY_RECTS {
            self.mark_full();
            return;
        }
        self.rects.push(clipped);
    }

    pub fn take_regions(&mut self) -> Vec<Rect> {
        if self.full_screen {
            self.full_screen = false;
            self.rects.clear();
            return vec![Rect::new(0, 0, self.screen_w, self.screen_h)];
        }
        let mut out = Vec::new();
        core::mem::swap(&mut out, &mut self.rects);
        out
    }
}

/// Linear 32-bit XRGB/ARGB double-buffered framebuffer with dirty-rectangle presentation.
pub struct DoubleBufferedFb {
    front_ptr: *mut u32,
    pub width: usize,
    pub height: usize,
    pub pitch_pixels: usize,
    back_buffer: Vec<u32>,
    pub dirty: DirtyRectTracker,
}

// SAFETY: Framebuffer access is synchronized by the single compositor owner / mutex.
unsafe impl Send for DoubleBufferedFb {}

impl DoubleBufferedFb {
    /// Creates a new double-buffered framebuffer wrapping the Limine/GOP linear framebuffer.
    ///
    /// # Safety
    /// `front_ptr` must point to a valid mapped linear framebuffer of at least
    /// `height * pitch_pixels * 4` bytes.
    pub unsafe fn new(
        front_ptr: *mut u32,
        width: usize,
        height: usize,
        pitch_bytes: usize,
    ) -> Self {
        let pitch_pixels = pitch_bytes / 4;
        Self {
            front_ptr,
            width,
            height,
            pitch_pixels,
            back_buffer: vec![0xFF0A_1020; width * height],
            dirty: DirtyRectTracker::new(width as i32, height as i32),
        }
    }

    #[inline(always)]
    pub fn put_pixel(&mut self, x: i32, y: i32, color: Color) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = (y as usize) * self.width + (x as usize);
        if color.a() == 255 {
            self.back_buffer[idx] = color.0;
        } else if color.a() > 0 {
            let dst = self.back_buffer[idx];
            self.back_buffer[idx] = color.blend_over(dst);
        }
    }

    pub fn fill_rect(&mut self, r: Rect, color: Color) {
        let screen = Rect::new(0, 0, self.width as i32, self.height as i32);
        let Some(c) = r.intersect(screen) else {
            return;
        };
        if color.a() == 255 {
            for row in c.y..c.bottom() {
                let start = (row as usize) * self.width + (c.x as usize);
                self.back_buffer[start..start + c.w as usize].fill(color.0);
            }
        } else if color.a() > 0 {
            for row in c.y..c.bottom() {
                let start = (row as usize) * self.width + (c.x as usize);
                for px in &mut self.back_buffer[start..start + c.w as usize] {
                    *px = color.blend_over(*px);
                }
            }
        }
    }

    pub fn draw_rect_outline(&mut self, r: Rect, color: Color) {
        if r.w <= 0 || r.h <= 0 {
            return;
        }
        self.fill_rect(Rect::new(r.x, r.y, r.w, 1), color);
        self.fill_rect(Rect::new(r.x, r.bottom() - 1, r.w, 1), color);
        self.fill_rect(Rect::new(r.x, r.y, 1, r.h), color);
        self.fill_rect(Rect::new(r.right() - 1, r.y, 1, r.h), color);
    }

    /// Draws a rounded rectangle using pure integer distance checks (fast interior fill).
    pub fn fill_rounded_rect(&mut self, r: Rect, radius: i32, color: Color) {
        if radius <= 0 || r.w <= 0 || r.h <= 0 {
            self.fill_rect(r, color);
            return;
        }
        let rad = radius.min(r.w / 2).min(r.h / 2);
        let r2 = rad * rad;

        // Fast center and side strips
        self.fill_rect(Rect::new(r.x + rad, r.y, r.w - 2 * rad, r.h), color);
        self.fill_rect(Rect::new(r.x, r.y + rad, rad, r.h - 2 * rad), color);
        self.fill_rect(Rect::new(r.right() - rad, r.y + rad, rad, r.h - 2 * rad), color);

        // 4 corner quadrants only
        for dy in 0..rad {
            for dx in 0..rad {
                let cx = rad - dx - 1;
                let cy = rad - dy - 1;
                if cx * cx + cy * cy <= r2 {
                    self.put_pixel(r.x + dx, r.y + dy, color);
                    self.put_pixel(r.right() - 1 - dx, r.y + dy, color);
                    self.put_pixel(r.x + dx, r.bottom() - 1 - dy, color);
                    self.put_pixel(r.right() - 1 - dx, r.bottom() - 1 - dy, color);
                }
            }
        }
    }

    /// Soft drop shadow approximation using concentric translucent rounded rects.
    pub fn draw_soft_shadow(&mut self, r: Rect, radius: i32) {
        for spread in (1..=3).rev() {
            let alpha = (4 - spread) as u8 * 18;
            let sr = Rect::new(
                r.x - spread + 2,
                r.y - spread + 4,
                r.w + spread * 2,
                r.h + spread * 2,
            );
            self.fill_rounded_rect(sr, radius + spread, Color::argb(alpha, 0, 0, 0));
        }
    }

    /// Draws a true rounded-corner 1px outline using integer distance checks.
    pub fn draw_rounded_outline(&mut self, r: Rect, radius: i32, color: Color) {
        if radius <= 0 || r.w <= 2 || r.h <= 2 {
            self.draw_rect_outline(r, color);
            return;
        }
        let rad = radius.min(r.w / 2).min(r.h / 2);
        let r_outer = rad * rad;
        let r_inner = (rad - 1) * (rad - 1);

        // Straight edges between corners
        self.fill_rect(Rect::new(r.x + rad, r.y, r.w - 2 * rad, 1), color);
        self.fill_rect(Rect::new(r.x + rad, r.bottom() - 1, r.w - 2 * rad, 1), color);
        self.fill_rect(Rect::new(r.x, r.y + rad, 1, r.h - 2 * rad), color);
        self.fill_rect(Rect::new(r.right() - 1, r.y + rad, 1, r.h - 2 * rad), color);

        for dy in 0..rad {
            for dx in 0..rad {
                let cx = rad - dx - 1;
                let cy = rad - dy - 1;
                let d2 = cx * cx + cy * cy;
                if d2 <= r_outer && d2 >= r_inner {
                    self.put_pixel(r.x + dx, r.y + dy, color);
                    self.put_pixel(r.right() - 1 - dx, r.y + dy, color);
                    self.put_pixel(r.x + dx, r.bottom() - 1 - dy, color);
                    self.put_pixel(r.right() - 1 - dx, r.bottom() - 1 - dy, color);
                }
            }
        }
    }

    /// Acrylic / Apple Liquid Glass approximation: 2D 5-tap integer frosted blur
    /// on the backbuffer followed by a rounded translucent tint overlay.
    pub fn draw_acrylic_rect(&mut self, r: Rect, radius: i32, tint: Color) {
        let screen = Rect::new(2, 2, self.width as i32 - 4, self.height as i32 - 4);
        if let Some(c) = r.intersect(screen) {
            let mut row_tmp = vec![0u32; c.w as usize];
            for y in c.y..c.bottom() {
                let row_up = ((y - 2) as usize) * self.width;
                let row_mid = (y as usize) * self.width;
                let row_dn = ((y + 2) as usize) * self.width;
                for i in 0..c.w as usize {
                    let x = c.x as usize + i;
                    let p0 = self.back_buffer[row_mid + x - 2];
                    let p1 = self.back_buffer[row_mid + x + 2];
                    let p2 = self.back_buffer[row_up + x];
                    let p3 = self.back_buffer[row_dn + x];
                    let p4 = self.back_buffer[row_mid + x];
                    let r_sum = ((p0 >> 16) & 0xFF)
                        + ((p1 >> 16) & 0xFF)
                        + ((p2 >> 16) & 0xFF)
                        + ((p3 >> 16) & 0xFF)
                        + ((p4 >> 16) & 0xFF);
                    let g_sum = ((p0 >> 8) & 0xFF)
                        + ((p1 >> 8) & 0xFF)
                        + ((p2 >> 8) & 0xFF)
                        + ((p3 >> 8) & 0xFF)
                        + ((p4 >> 8) & 0xFF);
                    let b_sum =
                        (p0 & 0xFF) + (p1 & 0xFF) + (p2 & 0xFF) + (p3 & 0xFF) + (p4 & 0xFF);
                    row_tmp[i] = 0xFF00_0000
                        | ((r_sum / 5) << 16)
                        | ((g_sum / 5) << 8)
                        | (b_sum / 5);
                }
                self.back_buffer[row_mid + c.x as usize..row_mid + c.x as usize + c.w as usize]
                    .copy_from_slice(&row_tmp);
            }
        }
        self.fill_rounded_rect(r, radius, tint);
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Color, scale: usize) {
        let mut cx = x;
        for ch in text.chars() {
            if ch == '\n' {
                cx = x;
                continue;
            }
            let g = glyph(ch);
            for (row, bits) in g.iter().enumerate() {
                for col in 0..FONT_W {
                    if (bits & (0x80 >> col)) != 0 {
                        if scale == 1 {
                            self.put_pixel(cx + col as i32, y + row as i32, color);
                        } else {
                            self.fill_rect(
                                Rect::new(
                                    cx + (col * scale) as i32,
                                    y + (row * scale) as i32,
                                    scale as i32,
                                    scale as i32,
                                ),
                                color,
                            );
                        }
                    }
                }
            }
            cx += (FONT_W * scale) as i32;
        }
    }

    pub fn copy_from_slice_region(&mut self, src: &[u32], region: Rect) {
        let screen = Rect::new(0, 0, self.width as i32, self.height as i32);
        let Some(c) = region.intersect(screen) else {
            return;
        };
        for row in c.y..c.bottom() {
            let off = (row as usize) * self.width + (c.x as usize);
            let len = c.w as usize;
            self.back_buffer[off..off + len].copy_from_slice(&src[off..off + len]);
        }
    }

    /// Blits dirty rectangles to the linear front buffer and emits a `FrameTimeUs`
    /// telemetry sample into the lock-free `TELEMETRY_RING`.
    pub fn present(&mut self, frame_time_us: u64, tsc: u64) {
        let regions = self.dirty.take_regions();
        for r in regions {
            for row in r.y..r.bottom() {
                let src_off = (row as usize) * self.width + (r.x as usize);
                let dst_off = (row as usize) * self.pitch_pixels + (r.x as usize);
                let count = r.w as usize;
                // SAFETY: `r` is clipped to screen bounds, and `front_ptr` is valid for
                // `height * pitch_pixels` u32 pixels.
                unsafe {
                    ptr::copy_nonoverlapping(
                        self.back_buffer.as_ptr().add(src_off),
                        self.front_ptr.add(dst_off),
                        count,
                    );
                }
            }
        }

        TELEMETRY_RING.push(TelemetrySample {
            timestamp_tsc: tsc,
            value: frame_time_us,
            aux: 0,
            kind: TelemetryEventKind::FrameTimeUs,
            cpu_id: 0,
        });
    }
}
