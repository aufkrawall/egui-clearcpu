//! Everything related to text, fonts, text layout, cursors etc.

pub mod cursor;
// CLEARCPU: sub-pixel (LCD) glyph coverage.
pub mod subpixel;
pub use subpixel::{LcdFilter, SubpixelMode};
mod face_store;
mod family;
mod font_data;
mod font_definitions;
mod font_face;
mod font_id;
mod font_provider;
mod font_tweak;
mod fonts;
mod galley_cache;
mod glyph_atlas;
mod glyph_blend;
mod glyph_rasterizer;
mod index;
mod styled_metrics;
mod text_layout;
mod text_layout_types;
mod unicode;

pub use {
    font_data::{Blob, FontData, FontVariationAxis},
    font_definitions::{FontDefinitions, FontInsert, FontPriority, InsertFontFamily},
    font_id::{FontFamily, FontId},
    font_provider::{FallbackRequest, FontProvider},
    font_tweak::{FontTweak, HintingTarget, SmoothHinting},
    fonts::{Fonts, FontsView, MAX_GLYPH_SIZE, MissingGlyphPolicy, ViewportKey},
    glyph_atlas::UvRect,
    glyph_blend::GlyphBlend,
    glyph_rasterizer::{
        GlyphBitmap, GlyphRasterizer, GlyphRasterizerRequest, RasterizedGlyph,
        has_emoji_presentation,
    },
    index::{ByteIndex, ByteRange, ByteRangeExt, CharIndex, CharRange, CharRangeExt},
    text_layout_types::*,
};

/// Suggested character to use to replace those in password text fields.
pub const PASSWORD_REPLACEMENT_CHAR: char = '•';

/// Controls how we render text
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct TextOptions {
    /// Maximum size of the font texture.
    pub max_texture_side: usize,

    /// Controls how to convert glyph colors when writing to the font atlas.
    pub color_transfer_function: crate::FontColorTransferFunction,

    /// Whether to enable font hinting
    ///
    /// (round some font coordinates to pixels for sharper text).
    ///
    /// Default is `true`.
    pub font_hinting: bool,

    /// Enable sub-pixel binning for glyphs.
    ///
    /// Sub-pixel binning renders each glyph at up to four fractional horizontal offsets,
    /// giving more even kerning at the cost of more atlas space.
    ///
    /// It also lead to text looking more blurry.
    ///
    /// This is always disabled for CJK characters (which have too many unique glyphs).
    ///
    /// Can be overridden per font with [`FontTweak::subpixel_binning`].
    ///
    /// Default: `true`.
    pub subpixel_binning: bool,

    /// CLEARCPU: rasterize glyphs with per-channel (LCD sub-pixel) coverage.
    ///
    /// This changes what an atlas texel *means*, so it is a contract with the renderer
    /// rather than a quality setting -- see [`crate::text::SubpixelMode`]. Only enable it
    /// when the active backend blends each channel against its own coverage. The software
    /// renderer always can; WGPU needs dual-source blending. A renderer that multiplies
    /// the atlas as an ordinary premultiplied texture draws rainbow-tinted text. LCD
    /// coverage uses `(cov_r, cov_g, cov_b, 0)`; alpha is a tag, never coverage.
    ///
    /// Default: [`SubpixelMode::Off`].
    pub subpixel: SubpixelMode,

    /// CLEARCPU: the FIR filter applied across sub-pixel samples.
    ///
    /// Unused when [`Self::subpixel`] is off.
    pub lcd_filter: LcdFilter,

    /// CLEARCPU: blend per-channel coverage toward grayscale.
    ///
    /// `1.0` is full sub-pixel rendering, `0.0` is grayscale. Mirrors `DirectWrite`'s
    /// `ClearType` level, which users set in the `ClearType` tuner.
    ///
    /// Default: `1.0`.
    pub cleartype_level: f32,

    /// CLEARCPU: gamma of the alpha correction in [`GlyphBlend`], `1.0..=2.2`.
    ///
    /// Applies to LCD text, and to grayscale text with
    /// [`crate::FontColorTransferFunction::AtBlend`]. Higher makes light text stronger and dark
    /// text thinner. `1.0` turns the correction off.
    ///
    /// Default: `1.8`, like Windows.
    pub text_gamma: f32,

    /// CLEARCPU: contrast boost of [`GlyphBlend`] for LCD text. Strengthens dark text only.
    ///
    /// Default: `0.5`, like Windows.
    pub text_contrast: f32,

    /// CLEARCPU: contrast boost of [`GlyphBlend`] for grayscale text with
    /// [`crate::FontColorTransferFunction::AtBlend`]. Strengthens dark text only.
    ///
    /// Default: `1.0`, like Windows.
    pub text_grayscale_contrast: f32,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            max_texture_side: 2048, // Small but portable
            color_transfer_function: crate::FontColorTransferFunction::default(),
            font_hinting: true,
            subpixel_binning: true,
            subpixel: SubpixelMode::Off,
            lcd_filter: LcdFilter::FREETYPE_DEFAULT,
            cleartype_level: 1.0,
            text_gamma: 1.8,
            text_contrast: 0.5,
            text_grayscale_contrast: 1.0,
        }
    }
}
