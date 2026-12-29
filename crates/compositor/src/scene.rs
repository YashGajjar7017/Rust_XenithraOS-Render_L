//! Retained Scene Graph, Offscreen Surface Cache, and Cubic-Eased Motion.

use alloc::vec;
use alloc::vec::Vec;

use crate::framebuffer::Rect;

/// Retained offscreen ARGB surface owned by a window or service.
pub struct OffscreenSurface {
    pub id: u32,
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
    pub damage: Vec<Rect>,
}

impl OffscreenSurface {
    pub fn new(id: u32, width: i32, height: i32) -> Self {
        let len = (width.max(1) as usize) * (height.max(1) as usize);
        Self {
            id,
            width,
            height,
            pixels: vec![0; len],
            damage: vec![Rect::new(0, 0, width, height)],
        }
    }

    pub fn mark_damage(&mut self, r: Rect) {
        self.damage.push(r);
    }

    pub fn clear_damage(&mut self) {
        self.damage.clear();
    }
}

/// Integer fixed-point cubic-eased animation state (`t` in `0..=256`).
#[derive(Debug, Clone, Copy)]
pub struct CubicAnim {
    pub progress: i32,
    pub target: i32,
    pub active: bool,
}

impl CubicAnim {
    pub const fn new_open() -> Self {
        Self {
            progress: 0,
            target: 256,
            active: true,
        }
    }

    pub fn step(&mut self) -> bool {
        if !self.active {
            return false;
        }
        let diff = self.target - self.progress;
        if diff.abs() <= 16 {
            self.progress = self.target;
            self.active = false;
        } else {
            self.progress += diff / 3;
        }
        true
    }

    /// Cubic ease-out factor in `0..=256`.
    pub fn eased_q8(&self) -> i32 {
        let inv = 256 - self.progress.clamp(0, 256);
        let inv3 = (inv * inv * inv) >> 16;
        (256 - inv3).clamp(0, 256)
    }
}

/// Scene graph node for retained compositing order & opacity.
#[derive(Debug, Clone, Copy)]
pub struct SceneNode {
    pub surface_id: u32,
    pub bounds: Rect,
    pub opacity_u8: u8,
    pub visible: bool,
}
