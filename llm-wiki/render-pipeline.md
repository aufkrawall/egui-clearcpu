# Render Pipeline

Last verified: 2026-12-22. Measurements are from 2026-11-27 unless noted.

Primary sources: `crates/egui_software/`, `crates/egui-wgpu/src/{renderer.rs,egui_lcd.wgsl}`,
`crates/epaint/src/text/{font_face.rs,subpixel.rs}`, `crates/eframe/src/native/software_integration.rs`.

## Layers

```
app                      decides sub-pixel mode, filter, gamma, contrast, background luminance
  |  style.visuals.text_options
epaint                   3x horizontal rasterization -> per-channel coverage in the atlas
egui-wgpu                optional dual-source pipeline for the font atlas
egui_software::Painter   shapes -> pixels
  |-- text               glyph blit with per-channel blending
  |-- aligned rect       span fill
  \-- anything else      epaint tessellator -> triangle rasterizer
eframe Renderer::Software
  |-- Windows            own DIB section -> BitBlt per changed rect
  \-- X11/Wayland/macOS  softbuffer
```

## What the app has to decide

The fork never reads system settings. Sub-pixel text is off until the app sets
`TextOptions::subpixel`, and it looks worse than grayscale where it does not fit. Turn it on only
if all of these hold:

- **The renderer can blend it.** The software renderer always can. For wgpu, ask
  `RenderState::supports_subpixel_text()`. Glow cannot.
- **The display has horizontal RGB or BGR stripes** and the user has sub-pixel smoothing enabled.
- **Nothing rescales the window afterwards:** no remote desktop, no DPI-unaware process, no
  rotated display.

`text_gamma` and `text_contrast` normally come from the platform. `text_background_luma` is the
luminance of the usual page background and `text_inverse_background_luma` that of surfaces with
text of the opposite polarity, such as a dark toast in a light theme. Both default to unknown
(`-1.0`); setting them makes GPU text match the CPU renderer.

## Rules that must not break

**A sub-pixel atlas is a contract.** With `SubpixelMode::Off` a texel is `(c, c, c, c)`. With
sub-pixel coverage, every non-empty texel is `(cov_r, cov_g, cov_b, 0)`: zero alpha is the tag,
never coverage. Empty texels are `(0, 0, 0, 0)`; colour glyphs keep a non-zero alpha. Renderers
read the mode from the atlas's own options, so rasterization and blending cannot disagree.

**The LCD pipeline is used only for glyphs.** That means `TextureId::default()`, not all vertices
at `WHITE_UV`, sub-pixel mode on, and an atlas that contains tagged texels. Relaxing any of these
treats plain geometry or images as coverage. If the pipeline is missing, tagged texels are
uploaded as mean coverage, so text becomes grayscale instead of invisible.

**Transformed text is grayscale.** Rotated, scaled or fractionally placed glyphs do not map one
texel to one pixel. Both renderers average the coverage in that case. Keeping the fringes would be
visibly wrong.

**The software renderer reimplements `egui_glow`; it does not invent its own rules.** Gamma-space
multiply, premultiplied blending, the rounding of clip rects and the half-texel offset all match
on purpose. Where a comment says "matches the GPU", changing the code changes output.

**No coverage anti-aliasing in the rasterizer.** epaint already builds anti-aliasing into the
geometry as a feathered edge. Adding coverage would count it twice and soften the whole UI.

**Shared edges are drawn exactly once.** Edge functions use 28.4 fixed point with a strict
top-left rule. Float edge tests leave cracks or blend a pixel twice, which shows as a bright seam
in translucent areas.

**Everything global that changes pixels belongs in `damage::FrameKey`.** A missing entry does not
fail a test by itself; it shows up as a region that is not repainted.
`global_render_state_changes_force_full_damage` changes one input at a time and needs a new case
for each new entry.

**Only the surface knows how old its buffer is.** An incremental repaint is correct only if the
missing frames are repainted too. The age comes from softbuffer or from the DIB, never from a
local "already presented" flag. A DIB that is kept for another window size reports age 0. Wayland
alternates two buffers, so an age of 2 is normal there.

**Paint and present errors are not fatal.** They are logged, the surface counts as unpainted, and
a retry follows after 50 ms. No synchronous repaint may be scheduled from inside `WM_PAINT`; it
would re-enter the paint.

**A hidden window must not keep the GPU alive.** `Frame`'s render state has to be cleared together
with the painter's, and managed textures are replayed from CPU copies afterwards. The font atlas
is replayed from `Context::fonts` instead of being copied.

## Sub-pixel rasterization

- Glyphs are filled at 3x horizontal resolution, then a symmetric 5-tap filter turns the samples
  into RGB coverage. The filter trades some sharpness for much less colour fringing.
- Bounds grow by one whole pixel per side. That keeps glyph offsets on whole pixels, which the 1:1
  blit depends on.
- Hinting runs against the real pixel grid, not at 3x.
- Fonts with their own hinting instructions use the LCD hinting mode. Autohinted fonts keep the
  requested mode, because the LCD mode would drop their horizontal grid-fitting.
- BGR swaps red and blue while blending. The filter is symmetric, so the atlas does not change.

## Blending

```
a'  = a * (1 + k * (1 - a))                      # contrast
out = ( src^g * a' + dst^g * (1 - a') ) ^ (1/g)  # gamma-space blend
```

This is an empirical match, not a published specification of DirectWrite's curve.

The CPU renderer knows the pixel below and applies the formula directly. The GPU cannot read it
during fixed-function blending, so the shader solves for the weight that gives the same result on
the background the app announced. It is exact on that surface only. Measured on D3D12 and Vulkan
with `Unorm` targets, upright text differs from the CPU by about 1 step of 255 on average and at
most 7 where two glyph quads overlap; italics by up to 8.

LCD edges are not dithered, so CPU and GPU output stay comparable.

## Grayscale weight

`FontColorTransferFunction::PolarityGamma` keeps raw coverage in the atlas. Each renderer applies
`alpha = coverage^e` and picks `e` by the text colour: above `epaint::polarity_split` the text
counts as light on dark. One curve in the shared atlas could not serve both, and made white labels
on dark surfaces too thin in a light theme.

On sRGB targets the ordinary pipeline blends in linear space, as in upstream, so grayscale text
does not match the CPU there. `Unorm` targets do.

## wgpu start-up and hiding

- `Renderer` compiles its pipelines when it first needs them. So eframe can present one cleared frame
  and show the window with it before.
- The first hidden frame drops the surfaces (`pause`). After 10 seconds the device goes too
  (`suspend`). Only the chosen adapter is kept, because listing adapters is most of the cost of
  creating a device on D3D12.
- The LCD shader is validated with Naga first. Then the pipeline is compiled inside error scopes
  that wait at most 250 ms. A failure drops only the LCD pipeline.

## Open points

- SIMD span fills could speed up the CPU renderer further.
- Taking glyph bitmaps from DirectWrite would match Windows exactly, but needs unhinted layout
  advances.
- Accepted limitations are in `known-debt.md`.
