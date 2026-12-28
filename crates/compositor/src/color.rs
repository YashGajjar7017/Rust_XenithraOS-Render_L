/// 32-bit ARGB color representation (`0xAARRGGBB`) with integer-only blending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct Color(pub u32);

impl Color {
    pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> Self {
        Self(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::argb(0xFF, r, g, b)
    }

    #[inline(always)]
    pub const fn a(self) -> u8 {
        ((self.0 >> 24) & 0xFF) as u8
    }

    #[inline(always)]
    pub const fn r(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }

    #[inline(always)]
    pub const fn g(self) -> u8 {
        ((self.0 >> 8) & 0xFF) as u8
    }

    #[inline(always)]
    pub const fn b(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    #[inline(always)]
    pub const fn with_alpha(self, a: u8) -> Self {
        Self((self.0 & 0x00FF_FFFF) | ((a as u32) << 24))
    }

    /// Integer alpha blend: `self` over `dst` (`src * a + dst * (255 - a)`).
    #[inline(always)]
    pub fn blend_over(self, dst: u32) -> u32 {
        let a = self.a() as u32;
        if a == 0 {
            return dst;
        }
        if a == 255 {
            return self.0;
        }
        let inv_a = 255 - a;
        let sr = (self.0 >> 16) & 0xFF;
        let sg = (self.0 >> 8) & 0xFF;
        let sb = self.0 & 0xFF;

        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;

        let r = (sr * a + dr * inv_a) / 255;
        let g = (sg * a + dg * inv_a) / 255;
        let b = (sb * a + db * inv_a) / 255;

        0xFF00_0000 | (r << 16) | (g << 8) | b
    }

    /// Linear integer interpolation between two opaque colors (`t` in `0..=255`).
    #[inline]
    pub fn lerp(c0: Self, c1: Self, t: u8) -> Self {
        let t = t as u32;
        let inv = 255 - t;
        let r = (c0.r() as u32 * inv + c1.r() as u32 * t) / 255;
        let g = (c0.g() as u32 * inv + c1.g() as u32 * t) / 255;
        let b = (c0.b() as u32 * inv + c1.b() as u32 * t) / 255;
        Self::rgb(r as u8, g as u8, b as u8)
    }
}

/// Windows 11 Fluent / Glassmorphic Dark-Mica inspired palette.
pub mod theme {
    use super::Color;

    pub const WALLPAPER_TOP: Color = Color::rgb(10, 18, 42);
    pub const WALLPAPER_BOTTOM: Color = Color::rgb(6, 9, 20);
    pub const WALLPAPER_GLOW_A: Color = Color::argb(165, 38, 128, 235);
    pub const WALLPAPER_GLOW_B: Color = Color::argb(135, 118, 68, 210);
    pub const WALLPAPER_GLOW_C: Color = Color::argb(95, 24, 180, 195);

    pub const WINDOW_BG: Color = Color::rgb(28, 31, 38);
    pub const WINDOW_SURFACE: Color = Color::rgb(38, 42, 52);
    pub const WINDOW_BORDER_FOCUSED: Color = Color::argb(215, 108, 178, 255);
    pub const WINDOW_BORDER_UNFOCUSED: Color = Color::argb(120, 75, 82, 98);
    pub const SPECULAR_RIM: Color = Color::argb(45, 255, 255, 255);

    pub const TITLEBAR_FOCUSED: Color = Color::argb(215, 34, 38, 48);
    pub const TITLEBAR_UNFOCUSED: Color = Color::argb(190, 28, 30, 38);

    pub const TASKBAR_GLASS: Color = Color::argb(175, 18, 22, 34);
    pub const PRISM_TOPBAR_GLASS: Color = Color::argb(185, 16, 20, 30);
    pub const PRISM_DOCK_GLASS: Color = Color::argb(170, 26, 32, 48);
    pub const PRISM_RIM: Color = Color::argb(110, 180, 220, 255);
    pub const START_MENU_GLASS: Color = Color::argb(228, 24, 28, 42);

    pub const ACCENT: Color = Color::rgb(76, 158, 255);
    pub const WEB3_CYAN: Color = Color::rgb(56, 224, 210);
    pub const WEB3_VIOLET: Color = Color::rgb(154, 108, 255);
    pub const ACCENT_HOVER: Color = Color::rgb(104, 176, 255);
    pub const CLOSE_HOVER: Color = Color::rgb(218, 54, 51);

    pub const TEXT_PRIMARY: Color = Color::rgb(242, 244, 248);
    pub const TEXT_SECONDARY: Color = Color::rgb(168, 176, 192);
    pub const TEXT_MUTED: Color = Color::rgb(112, 120, 136);

    pub const SHADOW_COLOR: Color = Color::argb(90, 0, 0, 0);
}
