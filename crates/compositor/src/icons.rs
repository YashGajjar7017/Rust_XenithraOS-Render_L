//! [ASSET: Procedural RGBA Vector-Rasterized Icon Set]
//! Generates crisp 32x32 premultiplied ARGB icons with gradients, rounded SDF shapes,
//! and specular highlights to replace 1-bit/flat squares.

use alloc::vec;
use alloc::vec::Vec;

use crate::color::Color;

pub const ICON_SIZE: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Browser,
    Explorer,
    Monitor,
    Notepad,
    Packages,
    Settings,
}

/// Rasterizes a 32x32 ARGB icon into a flat pixel buffer.
pub fn rasterize_icon(kind: IconKind) -> Vec<u32> {
    let mut px = vec![0u32; ICON_SIZE * ICON_SIZE];
    let (top_c, bot_c, glyph_c) = match kind {
        IconKind::Browser => (
            Color::rgb(56, 172, 255),
            Color::rgb(34, 96, 224),
            Color::rgb(235, 250, 255),
        ),
        IconKind::Explorer => (
            Color::rgb(255, 212, 86),
            Color::rgb(224, 148, 32),
            Color::rgb(255, 246, 210),
        ),
        IconKind::Monitor => (
            Color::rgb(52, 224, 210),
            Color::rgb(22, 132, 178),
            Color::rgb(232, 255, 252),
        ),
        IconKind::Notepad => (
            Color::rgb(132, 182, 255),
            Color::rgb(78, 120, 218),
            Color::rgb(244, 248, 255),
        ),
        IconKind::Packages => (
            Color::rgb(172, 118, 255),
            Color::rgb(106, 56, 212),
            Color::rgb(244, 236, 255),
        ),
        IconKind::Settings => (
            Color::rgb(112, 218, 182),
            Color::rgb(46, 152, 124),
            Color::rgb(236, 255, 248),
        ),
    };

    let rad = 8i32;
    let r2 = rad * rad;
    for y in 0..ICON_SIZE {
        let t = ((y * 255) / (ICON_SIZE - 1)) as u8;
        let bg = Color::lerp(top_c, bot_c, t);
        for x in 0..ICON_SIZE {
            let ix = x as i32;
            let iy = y as i32;
            let mut inside = true;
            let mut alpha = 255u8;

            // Rounded squircle mask with 1px AA edge
            let cx = if ix < rad {
                rad - ix - 1
            } else if ix >= ICON_SIZE as i32 - rad {
                ix - (ICON_SIZE as i32 - rad)
            } else {
                0
            };
            let cy = if iy < rad {
                rad - iy - 1
            } else if iy >= ICON_SIZE as i32 - rad {
                iy - (ICON_SIZE as i32 - rad)
            } else {
                0
            };
            if cx > 0 && cy > 0 {
                let d2 = cx * cx + cy * cy;
                if d2 > r2 + 6 {
                    inside = false;
                } else if d2 > r2 {
                    alpha = 128;
                }
            }

            if !inside {
                continue;
            }

            let mut col = bg.with_alpha(alpha);
            // Inner vector-style emblem per icon kind
            let draw_emblem = match kind {
                IconKind::Browser => (ix - 16) * (ix - 16) + (iy - 16) * (iy - 16) <= 64
                    && (ix - 16) * (ix - 16) + (iy - 16) * (iy - 16) >= 24,
                IconKind::Explorer => (iy >= 10 && iy <= 22 && ix >= 7 && ix <= 24)
                    && !(iy <= 12 && ix >= 16),
                IconKind::Monitor => (iy == 16 && ix >= 6 && ix <= 25)
                    || (ix >= 11 && ix <= 13 && iy >= 10 && iy <= 22)
                    || (ix >= 18 && ix <= 20 && iy >= 12 && iy <= 20),
                IconKind::Notepad => (ix >= 8 && ix <= 23) && (iy == 10 || iy == 15 || iy == 20),
                IconKind::Packages => (ix >= 9 && ix <= 22 && iy >= 9 && iy <= 22)
                    && (ix == 9 || ix == 22 || iy == 9 || iy == 22 || ix == 15 || iy == 15),
                IconKind::Settings => {
                    let d2 = (ix - 16) * (ix - 16) + (iy - 16) * (iy - 16);
                    d2 <= 64 && d2 >= 20
                }
            };

            if draw_emblem {
                col = glyph_c.with_alpha(alpha);
            } else if iy == 1 {
                // Top specular rim
                col = Color::argb(alpha.min(180), 255, 255, 255);
            }
            px[y * ICON_SIZE + x] = col.0;
        }
    }
    px
}
