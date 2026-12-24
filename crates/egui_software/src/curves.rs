//! Coverage-to-alpha tables for text.
//!
//! [`epaint::text::GlyphBlend`] defines how much a glyph's coverage counts, and that depends on
//! the text colour. Evaluating it for each pixel would be slow, but there are only 256 coverage
//! values and few text colours in a frame. So this keeps a table per recently used colour.
//!
//! The shaders of `egui-wgpu` and `egui_glow` evaluate the same formula in float; the results
//! agree up to rounding.

use ecolor::Color32;
use epaint::{FontColorTransferFunction, text::GlyphBlend, text::TextOptions};

/// How many text colours keep their tables. A screen rarely uses more at the same time.
const CACHED_COLORS: usize = 16;

/// The tables for one text colour.
pub(crate) struct ColorCurves {
    /// Unmultiplied text colour.
    rgb: [u8; 3],
    /// Alpha for LCD coverage, per channel.
    lcd: [[u8; 256]; 3],
    /// Alpha for grayscale coverage, or `None` if the atlas already holds final alpha.
    gray: Option<[u8; 256]>,
}

impl ColorCurves {
    fn new(blend: &GlyphBlend, gray_at_blend: bool, rgb: [u8; 3]) -> Self {
        let text = rgb.map(|c| f32::from(c) / 255.0);
        let mut lcd = [[0; 256]; 3];
        let mut gray = [0; 256];
        for coverage in 0..=255_u8 {
            let i = usize::from(coverage);
            let c = f32::from(coverage) / 255.0;
            for (table, alpha) in lcd.iter_mut().zip(blend.lcd_alpha([c; 3], text)) {
                table[i] = to_u8(alpha);
            }
            gray[i] = to_u8(blend.grayscale_alpha(c, text));
        }
        Self {
            rgb,
            lcd,
            gray: gray_at_blend.then_some(gray),
        }
    }

    /// Blend LCD coverage of this text colour, with the text's `opacity`, over an `XRGB` pixel.
    #[inline(always)]
    pub fn blend_lcd(&self, coverage: [u8; 3], opacity: u8, dst: u32) -> u32 {
        let alpha = |i: usize| self.lcd[i][usize::from(coverage[i])];
        mix(self.rgb, [alpha(0), alpha(1), alpha(2)], opacity, dst)
    }

    /// Turn raw grayscale coverage from the font atlas into alpha.
    ///
    /// Only `(c, c, c, c)` is coverage. Anything else, such as an LCD texel or a colour glyph,
    /// is returned unchanged.
    #[inline(always)]
    pub fn correct_gray(&self, texel: Color32) -> Color32 {
        let [r, g, b, a] = texel.to_array();
        match &self.gray {
            Some(table) if r == a && g == a && b == a => {
                let a = table[usize::from(a)];
                Color32::from_rgba_premultiplied(a, a, a, a)
            }
            _ => texel,
        }
    }
}

/// The correction without tables, for a colour that is used for a single pixel.
#[derive(Clone, Copy)]
pub(crate) struct DirectCurves {
    blend: GlyphBlend,
    gray_at_blend: bool,
}

impl DirectCurves {
    /// Like [`ColorCurves::blend_lcd`].
    pub fn blend_lcd(self, rgb: [u8; 3], coverage: [u8; 3], opacity: u8, dst: u32) -> u32 {
        let float = |c: [u8; 3]| c.map(|c| f32::from(c) / 255.0);
        let alpha = self.blend.lcd_alpha(float(coverage), float(rgb));
        mix(rgb, alpha.map(to_u8), opacity, dst)
    }

    /// Like [`ColorCurves::correct_gray`].
    pub fn correct_gray(self, rgb: [u8; 3], texel: Color32) -> Color32 {
        let [r, g, b, a] = texel.to_array();
        if !self.gray_at_blend || r != a || g != a || b != a {
            return texel;
        }
        let text = rgb.map(|c| f32::from(c) / 255.0);
        let a = to_u8(self.blend.grayscale_alpha(f32::from(a) / 255.0, text));
        Color32::from_rgba_premultiplied(a, a, a, a)
    }
}

/// `rgb` over an `XRGB` pixel with one alpha per channel.
#[inline(always)]
fn mix(rgb: [u8; 3], alpha: [u8; 3], opacity: u8, dst: u32) -> u32 {
    let mut out = 0;
    for (i, shift) in [16, 8, 0].into_iter().enumerate() {
        let mut alpha = u32::from(alpha[i]);
        if opacity != 255 {
            alpha = div_255(alpha * u32::from(opacity));
        }
        let src = u32::from(rgb[i]);
        out |= div_255(src * alpha + ((dst >> shift) & 0xff) * (255 - alpha)) << shift;
    }
    out
}

/// The text correction in use and the tables made for it.
pub(crate) struct TextCurves {
    blend: GlyphBlend,
    /// Whether the atlas holds raw grayscale coverage ([`FontColorTransferFunction::AtBlend`]).
    gray_at_blend: bool,
    colors: Vec<ColorCurves>,
    /// The entry to replace next once the cache is full.
    oldest: usize,
}

impl Default for TextCurves {
    fn default() -> Self {
        Self::new(&TextOptions::default())
    }
}

impl TextCurves {
    fn new(options: &TextOptions) -> Self {
        Self {
            blend: options.into(),
            gray_at_blend: options.color_transfer_function == FontColorTransferFunction::AtBlend,
            colors: Vec::new(),
            oldest: 0,
        }
    }

    /// Follow new text options. The tables are kept if nothing about the correction changed.
    pub fn set_options(&mut self, options: &TextOptions) {
        let new = Self::new(options);
        if new.key() != self.key() {
            *self = new;
        }
    }

    /// Everything that changes pixels, for the damage tracker.
    pub fn key(&self) -> (GlyphBlend, bool) {
        (self.blend, self.gray_at_blend)
    }

    /// The same correction without tables.
    pub fn direct(&self) -> DirectCurves {
        DirectCurves {
            blend: self.blend,
            gray_at_blend: self.gray_at_blend,
        }
    }

    /// The tables for text of this unmultiplied colour.
    pub fn for_color(&mut self, rgb: [u8; 3]) -> &ColorCurves {
        let cached = self.colors.iter().position(|curves| curves.rgb == rgb);
        let index = cached.unwrap_or_else(|| {
            let curves = ColorCurves::new(&self.blend, self.gray_at_blend, rgb);
            if self.colors.len() < CACHED_COLORS {
                self.colors.push(curves);
                self.colors.len() - 1
            } else {
                let index = self.oldest;
                self.oldest = (index + 1) % CACHED_COLORS;
                self.colors[index] = curves;
                index
            }
        });
        &self.colors[index]
    }
}

#[inline]
fn to_u8(alpha: f32) -> u8 {
    (alpha * 255.0).round() as u8
}

/// `value / 255`, rounded to nearest.
#[inline(always)]
fn div_255(value: u32) -> u32 {
    (value + 127) / 255
}

#[cfg(test)]
mod tests {
    use super::{CACHED_COLORS, TextCurves};
    use ecolor::Color32;
    use epaint::{FontColorTransferFunction, text::TextOptions};

    fn curves(gamma: f32, contrast: f32) -> TextCurves {
        TextCurves::new(&TextOptions {
            text_gamma: gamma,
            text_contrast: contrast,
            text_grayscale_contrast: contrast,
            color_transfer_function: FontColorTransferFunction::AtBlend,
            ..Default::default()
        })
    }

    const PAGE: u32 = 0x0019_1919;

    #[test]
    fn no_coverage_keeps_the_pixel_and_full_coverage_is_the_text_color() {
        let mut curves = curves(1.8, 0.5);
        for rgb in [[0, 0, 0], [0x4c, 0xc2, 0xff], [255; 3]] {
            let color = curves.for_color(rgb);
            let text = crate::pack_rgb(rgb[0], rgb[1], rgb[2]);
            assert_eq!(color.blend_lcd([0; 3], 255, PAGE), PAGE);
            assert_eq!(color.blend_lcd([255; 3], 255, PAGE), text);
            assert_eq!(color.blend_lcd([255; 3], 0, PAGE), PAGE);
        }
    }

    #[test]
    fn the_correction_lifts_light_text_and_thins_dark_text() {
        let mut curves = curves(1.8, 0.0);
        let coverage = Color32::from_white_alpha(128);
        let light = curves.for_color([255; 3]).correct_gray(coverage).a();
        let dark = curves.for_color([0; 3]).correct_gray(coverage).a();
        assert!(light > 128 && dark < 128, "light {light}, dark {dark}");
    }

    #[test]
    fn tables_and_direct_evaluation_agree() {
        let mut curves = curves(1.8, 0.5);
        let direct = curves.direct();
        for rgb in [[0x1a; 3], [0x4c, 0xc2, 0xff], [255; 3]] {
            for c in 0..=255_u8 {
                let coverage = [c, 255 - c, c / 2];
                let gray = Color32::from_rgba_premultiplied(c, c, c, c);
                let table = curves.for_color(rgb);
                assert_eq!(
                    table.blend_lcd(coverage, 100, PAGE),
                    direct.blend_lcd(rgb, coverage, 100, PAGE)
                );
                assert_eq!(table.correct_gray(gray), direct.correct_gray(rgb, gray));
            }
        }
    }

    #[test]
    fn only_grayscale_coverage_is_corrected() {
        let mut curves = curves(1.8, 1.0);
        let white = curves.for_color([255; 3]);
        for texel in [
            Color32::from_rgba_premultiplied(90, 60, 30, 0),
            Color32::from_rgba_premultiplied(100, 30, 20, 200),
            Color32::WHITE,
            Color32::TRANSPARENT,
        ] {
            assert_eq!(white.correct_gray(texel), texel);
        }

        // An atlas with final alpha is left alone.
        let mut baked = TextCurves::default();
        let coverage = Color32::from_white_alpha(128);
        assert_eq!(baked.for_color([255; 3]).correct_gray(coverage), coverage);
    }

    /// More colours than the cache holds must not mix up their tables.
    #[test]
    fn a_full_cache_still_returns_the_right_color() {
        let mut curves = curves(1.8, 0.5);
        for _ in 0..2 {
            for i in 0..(CACHED_COLORS as u8 + 3) {
                let rgb = [i, 255 - i, 7];
                assert_eq!(curves.for_color(rgb).rgb, rgb);
                assert!(curves.colors.len() <= CACHED_COLORS);
            }
        }
    }

    #[test]
    fn new_options_replace_the_tables() {
        let mut curves = curves(1.8, 0.0);
        let before = curves.for_color([255; 3]).blend_lcd([128; 3], 255, 0);
        curves.set_options(&TextOptions {
            text_gamma: 1.0,
            text_contrast: 0.0,
            ..Default::default()
        });
        let after = curves.for_color([255; 3]).blend_lcd([128; 3], 255, 0);
        assert_eq!(after, 0x0080_8080, "gamma 1 is plain blending");
        assert!(before > after);
    }
}
