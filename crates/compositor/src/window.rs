use alloc::boxed::Box;
use alloc::string::String;

use crate::color::Color;
use crate::framebuffer::{DoubleBufferedFb, Rect};
use crate::input::InputEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowState {
    Normal,
    Minimized,
    Maximized,
    SnappedLeft,
    SnappedRight,
}

/// Actions returned by an application when handling input events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppAction {
    None,
    Redraw,
    Close,
    OpenTextFile(String),
    OpenExeFile(String),
    LaunchApp(&'static str),
}

/// Clipped 2D drawing surface in window-local coordinates.
pub struct Canvas<'a> {
    fb: &'a mut DoubleBufferedFb,
    bounds: Rect,
}

impl<'a> Canvas<'a> {
    pub fn new(fb: &'a mut DoubleBufferedFb, bounds: Rect) -> Self {
        Self { fb, bounds }
    }

    pub fn width(&self) -> i32 {
        self.bounds.w
    }

    pub fn height(&self) -> i32 {
        self.bounds.h
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let r = Rect::new(self.bounds.x + x, self.bounds.y + y, w, h);
        if let Some(clipped) = r.intersect(self.bounds) {
            self.fb.fill_rect(clipped, color);
        }
    }

    pub fn fill_rounded_rect(&mut self, x: i32, y: i32, w: i32, h: i32, radius: i32, color: Color) {
        let r = Rect::new(self.bounds.x + x, self.bounds.y + y, w, h);
        if let Some(clipped) = r.intersect(self.bounds) {
            if clipped == r {
                self.fb.fill_rounded_rect(r, radius, color);
            } else {
                self.fb.fill_rect(clipped, color);
            }
        }
    }

    pub fn draw_rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let r = Rect::new(self.bounds.x + x, self.bounds.y + y, w, h);
        if let Some(clipped) = r.intersect(self.bounds) {
            self.fb.draw_rect_outline(clipped, color);
        }
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: Color, scale: usize) {
        if y < 0 || y + 8 * (scale as i32) > self.bounds.h {
            return;
        }
        let max_chars = ((self.bounds.w - x).max(0) as usize) / (8 * scale.max(1));
        if max_chars == 0 {
            return;
        }
        // Clip string length to fit client width.
        let mut end = 0;
        for (idx, (byte_idx, ch)) in text.char_indices().enumerate() {
            if idx >= max_chars {
                break;
            }
            end = byte_idx + ch.len_utf8();
        }
        self.fb
            .draw_text(self.bounds.x + x, self.bounds.y + y, &text[..end], color, scale);
    }

    pub fn draw_line_v(&mut self, x: i32, y0: i32, y1: i32, color: Color) {
        let top = y0.min(y1);
        let h = (y1 - y0).abs().max(1);
        self.fill_rect(x, top, 1, h, color);
    }

    pub fn draw_line_h(&mut self, x0: i32, x1: i32, y: i32, color: Color) {
        let left = x0.min(x1);
        let w = (x1 - x0).abs().max(1);
        self.fill_rect(left, y, w, 1, color);
    }
}

/// Trait implemented by all GUI applications hosted in the compositor.
pub trait WindowApp: Send {
    fn title(&self) -> &str;
    fn app_id(&self) -> &'static str;
    fn render(&mut self, canvas: &mut Canvas<'_>, focused: bool);
    fn handle_event(&mut self, event: &InputEvent) -> AppAction;
    fn tick(&mut self) -> bool {
        false
    }
}

/// Metadata + owned application instance for a compositor window.
pub struct ManagedWindow {
    pub id: WindowId,
    pub rect: Rect,
    pub restore_rect: Rect,
    pub state: WindowState,
    pub min_w: i32,
    pub min_h: i32,
    pub anim_progress: i32,
    pub app: Box<dyn WindowApp>,
}

impl ManagedWindow {
    pub const TITLEBAR_H: i32 = 34;

    pub fn client_rect(&self) -> Rect {
        Rect::new(
            self.rect.x + 1,
            self.rect.y + Self::TITLEBAR_H,
            (self.rect.w - 2).max(1),
            (self.rect.h - Self::TITLEBAR_H - 1).max(1),
        )
    }

    pub fn titlebar_rect(&self) -> Rect {
        Rect::new(self.rect.x, self.rect.y, self.rect.w, Self::TITLEBAR_H)
    }

    pub fn close_btn_rect(&self) -> Rect {
        Rect::new(self.rect.x + 14, self.rect.y + 10, 14, 14)
    }

    pub fn min_btn_rect(&self) -> Rect {
        Rect::new(self.rect.x + 34, self.rect.y + 10, 14, 14)
    }

    pub fn max_btn_rect(&self) -> Rect {
        Rect::new(self.rect.x + 54, self.rect.y + 10, 14, 14)
    }
}
