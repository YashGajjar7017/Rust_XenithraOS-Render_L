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

/// Hot-swappable Theme Mode (Dark Fluent Glass vs. Light Mica).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    DarkFluentGlass,
    LightMica,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub mode: ThemeMode,
    pub accent: Color,
    pub window_bg: Color,
    pub window_surface: Color,
    pub titlebar_focused: Color,
    pub titlebar_unfocused: Color,
    pub dock_glass: Color,
    pub topbar_glass: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub border_focused: Color,
}

impl ThemePalette {
    pub const fn dark_fluent(accent: Color) -> Self {
        Self {
            mode: ThemeMode::DarkFluentGlass,
            accent,
            window_bg: theme::WINDOW_BG,
            window_surface: theme::WINDOW_SURFACE,
            titlebar_focused: theme::TITLEBAR_FOCUSED,
            titlebar_unfocused: theme::TITLEBAR_UNFOCUSED,
            dock_glass: theme::PRISM_DOCK_GLASS,
            topbar_glass: theme::PRISM_TOPBAR_GLASS,
            text_primary: theme::TEXT_PRIMARY,
            text_secondary: theme::TEXT_SECONDARY,
            border_focused: theme::WINDOW_BORDER_FOCUSED,
        }
    }

    pub const fn light_mica(accent: Color) -> Self {
        Self {
            mode: ThemeMode::LightMica,
            accent,
            window_bg: Color::rgb(242, 245, 250),
            window_surface: Color::rgb(228, 234, 244),
            titlebar_focused: Color::argb(225, 236, 242, 252),
            titlebar_unfocused: Color::argb(200, 224, 230, 240),
            dock_glass: Color::argb(190, 236, 242, 252),
            topbar_glass: Color::argb(195, 238, 244, 252),
            text_primary: Color::rgb(22, 26, 36),
            text_secondary: Color::rgb(78, 88, 108),
            border_focused: accent,
        }
    }
}

pub static ACTIVE_THEME: spin::RwLock<ThemePalette> =
    spin::RwLock::new(ThemePalette::dark_fluent(theme::ACCENT));

/// Windows 11 Fluent / Glassmorphic Dark-Mica inspired palette.
pub mod theme {
    use super::Color;

    pub const WALLPAPER_TOP: Color = Color::rgb(14, 34, 82);
    pub const WALLPAPER_BOTTOM: Color = Color::rgb(10, 18, 46);
    pub const WALLPAPER_GLOW_A: Color = Color::argb(210, 40, 185, 245);
    pub const WALLPAPER_GLOW_B: Color = Color::argb(185, 148, 72, 240);
    pub const WALLPAPER_GLOW_C: Color = Color::argb(150, 42, 224, 200);

    pub const WINDOW_BG: Color = Color::argb(182, 20, 26, 42);
    pub const WINDOW_SURFACE: Color = Color::argb(145, 34, 42, 64);
    pub const WINDOW_BORDER_FOCUSED: Color = Color::argb(225, 110, 215, 255);
    pub const WINDOW_BORDER_UNFOCUSED: Color = Color::argb(130, 120, 140, 175);
    pub const SPECULAR_RIM: Color = Color::argb(75, 255, 255, 255);

    pub const TITLEBAR_FOCUSED: Color = Color::argb(150, 34, 42, 64);
    pub const TITLEBAR_UNFOCUSED: Color = Color::argb(120, 24, 28, 42);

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
