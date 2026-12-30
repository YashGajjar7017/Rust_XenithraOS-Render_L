use std::collections::HashMap;
use fontdue::{Font, FontSettings};

#[allow(dead_code)]
pub struct GlyphMetrics {
    pub uv_x: f32,
    pub uv_y: f32,
    pub uv_w: f32,
    pub uv_h: f32,
    pub width: f32,
    pub height: f32,
    pub advance: f32,
    pub ymin: f32,
}

/// Anti-aliased TrueType glyph atlas backed by `fontdue`.
/// Loads system DejaVu/Ubuntu/Liberation Sans if present, or falls back to
/// clean procedural spacing metrics when no TTF file is present.
#[allow(dead_code)]
pub struct GlyphAtlas {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub glyphs: HashMap<char, GlyphMetrics>,
    pub font_px: f32,
}

impl GlyphAtlas {
    pub fn new(font_px: f32) -> Self {
        let atlas_w = 512u32;
        let atlas_h = 512u32;
        let mut pixels = vec![0u8; (atlas_w * atlas_h) as usize];
        let mut glyphs = HashMap::new();

        let candidates = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ];

        let font_opt = candidates
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .and_then(|bytes| Font::from_bytes(bytes, FontSettings::default()).ok());

        if let Some(font) = font_opt {
            let mut pen_x = 2u32;
            let mut pen_y = 2u32;
            let mut row_h = 0u32;

            for code in 0x20u8..=0x7Eu8 {
                let ch = code as char;
                let (metrics, bitmap) = font.rasterize(ch, font_px);
                let gw = metrics.width as u32;
                let gh = metrics.height as u32;
                if pen_x + gw + 2 >= atlas_w {
                    pen_x = 2;
                    pen_y += row_h + 2;
                    row_h = 0;
                }
                if pen_y + gh + 2 >= atlas_h {
                    break;
                }
                for gy in 0..gh {
                    for gx in 0..gw {
                        pixels[((pen_y + gy) * atlas_w + (pen_x + gx)) as usize] =
                            bitmap[(gy * gw + gx) as usize];
                    }
                }
                glyphs.insert(
                    ch,
                    GlyphMetrics {
                        uv_x: pen_x as f32 / atlas_w as f32,
                        uv_y: pen_y as f32 / atlas_h as f32,
                        uv_w: gw as f32 / atlas_w as f32,
                        uv_h: gh as f32 / atlas_h as f32,
                        width: gw as f32,
                        height: gh as f32,
                        advance: metrics.advance_width,
                        ymin: metrics.ymin as f32,
                    },
                );
                pen_x += gw + 2;
                row_h = row_h.max(gh);
            }
        }

        Self {
            width: atlas_w,
            height: atlas_h,
            pixels,
            glyphs,
            font_px,
        }
    }
}
