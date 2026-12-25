# Fork changelog

Changes of this fork relative to upstream egui. Upstream's own changes are in
[CHANGELOG.md](CHANGELOG.md). Tags are named `<egui release>-clearcpu.<n>`.

## 0.38.1-clearcpu.7 - 2026-12-25

### Fixed

- **CPU renderer, `MAX_BUFFER_AGE` damage history:** `DamageTracker::plan` no longer evicts the
  oldest history entry before ORing `buffer_age - 1` prior frames, preventing stale tiles on
  age-`MAX_BUFFER_AGE` swapchain buffers.
- **CPU renderer, additive blending and bounds guards:** `span::blend_uniform_span`, `span::fill`,
  and textured-rect blitters preserve additive premultiplied colors (`a == 0` with non-zero RGB)
  instead of skipping them; `coalesce_dirty_rects` caps pairwise merging at 64 strips to prevent
  cubic blowup on scattered frames; and `fast_textured_rect` / `fast_rect_interior_split` guard
  against extreme coordinates, UVs, and stroke widths.
- **AccessKit atomic mirror synchronization:** `Context::enable_accesskit` and `disable_accesskit`
  now update the atomic mirrors while holding the `Context` write lock with `Release`/`Acquire`
  ordering, preventing concurrent enable/disable calls from desynchronizing `is_accesskit_enabled`.

## 0.38.1-clearcpu.6 - 2026-12-25

### Improved

- **CPU renderer, damage coalescing and fast paths:** widely separated dirty regions (such as
  sidebar cards and a chart edge) now merge greedily by minimum wasted area instead of collapsing
  into one full-window bounding box; leading opaque panels skip redundant background clears;
  axis-aligned integer-width line segments, non-atlas textured rectangles (icons), and large
  rounded/stroked rectangle interiors take dedicated fast paths instead of full-area triangle
  rasterization; and all remaining libm rounding calls, per-frame tessellator rebuilds, and
  per-frame damage-history allocations are removed.
- **CPU renderer, blending and text blitting:** translucent fills and uniform triangles share a
  4-pixel auto-vectorizable integer SWAR blender; text blitting hoists curve lookups per color run,
  walks standard 4-vertex glyph quads directly, uses a single 256-byte table for achromatic LCD
  text, and uses divide-free integer blending for opaque LCD and grayscale glyphs.
- **Text layout, glyph rasterization, and AccessKit overhead:** `FontsView::layout` /
  `layout_no_wrap` cache hits no longer allocate `Vec<LayoutSection>`; glyph rasterization reuses
  per-thread `vello_cpu` and `kurbo::BezPath` scratch buffers and filters RGBA alpha in place; and
  AccessKit queries skip acquiring the `Context` lock while AccessKit is disabled.
- **GPU renderer startup:** `egui-wgpu` now creates the `egui.wgsl` shader module in parallel with
  the LCD pipeline and compiles the `clear.wgsl` pipeline lazily only when a frame emits
  `Primitive::Clear`.

## 0.38.1-clearcpu.5 - 2026-12-24

### Improved

- **Text like Windows' own:** sub-pixel text and `AtBlend` grayscale text use the blend formula of
  DirectWrite. With Windows' parameters, the pixels match Direct2D up to rounding.
- **GPU and CPU text match on every background:** the GPU no longer has to know the page colour.
  They now differ by at most 3 of 255 on normal (`Unorm`) surfaces; before, up to 8. This includes
  OpenGL's grayscale text.
- **Round letters:** curves in small sub-pixel text are drawn exactly. Their lines were up to a
  quarter of a pixel off.

### Changed

- **`FontColorTransferFunction::AtBlend`** replaces `PolarityGamma`. The weight of grayscale text now
  comes from `text_gamma` and the new `TextOptions::text_grayscale_contrast`.
- **`text_gamma` and `text_contrast`** now mean the same as in DirectWrite. Pass the platform's values
  unchanged. For plain blending, as in FreeType with cairo, use gamma 1 and contrast 0.
- **Removed:** `TextOptions::text_background_luma` and `text_inverse_background_luma`,
  `epaint::polarity_split`, `epaint::text_is_light`, and the separate text setters of the painters.
  Use `set_text_options`.

## 0.38.1-clearcpu.4 - 2026-12-24

### New

- **`eframe::Frame::prepare_to_show`:** an app whose window is hidden can have the GPU device and the
  pipelines created before it shows the window, for example while the mouse button is down on its tray
  icon. The first frame then follows at once. If the window stays hidden, they are released again after
  10 seconds.

### Improved

- **GPU renderer, start and restore:** the shaders compile about four times faster on D3D12 (34 ms
  instead of 148 ms on one PC). This shortens the first start, and showing a window that was hidden for
  more than 10 seconds.
- **CPU renderer, resizing on Windows:** the frame buffer is kept from one step of a resize to the
  next. In a 2240 x 1680 window that saves about 1.5 ms per step.
- **CPU renderer, hidden windows on Windows:** the frame buffer is released 10 seconds after the window
  was hidden or minimized, as on Linux: 15 MB for a window of that size.
- **Disabled and faded text:** fading a text no longer copies its layout on every frame. The CPU
  renderer also stops repainting such text while it does not change, for example the disabled entries
  of an open menu.

## 0.38.1-clearcpu.3 - 2026-12-22

### Changed

- **wgpu 31 and glow 0.18** instead of 30 and 0.17. An app that names these crates itself has to move
  along. See wgpu's changelog for its API changes.
- The recursion limit in `egui-wgpu` is gone, because wgpu 31 does not need it.

## 0.38.1-clearcpu.2 - 2026-12-22

Same upstream version as before, with fewer and smaller changes to upstream's files.

### Changed

- **wgpu API:** `RenderState::renderer` is the same field as in upstream again. Gone are
  `RenderState::ensure_renderer`, `create_without_renderer` and `supports_subpixel_text` (use
  `Renderer::supports_subpixel_text(&device)`), `Painter::ensure_renderer`, `needs_primer` and
  `subpixel_text`.
- **GPU memory:** eframe uses upstream's device limits and memory hints again. Apps that want less can
  set them in `WgpuSetupCreateNew::device_descriptor`. Vertex and index buffers no longer shrink.
- **wgpu logs:** one line for each new device and one for the pipelines replace the start-up summary
  and "Revealing the window".
- **Zoom and scroll in one frame:** if Ctrl is pressed or released between two wheel events of the same
  frame, the last state counts for both, as in upstream.

## 0.38.1-clearcpu.1 - 2026-12-22

Based on upstream's `main` of 2026-12-17: egui 0.38.1 plus newer commits
([`74e4dac7a`](https://github.com/emilk/egui/commit/74e4dac7ac472446af76e8e6ec85581bb777fdfb)).
Upstream's [CHANGELOG.md](CHANGELOG.md) lists what changed there since 0.36.1.

### Fixed

- **Start in the tray with glow:** a window the app hides in its first frame no longer appears in
  the second one.
- **Covered windows with glow:** a window behind others no longer repaints without end.

### Changed

- **Menu key:** the fork's `Key::ContextMenu` is gone. Upstream has the key now, as `Key::Menu`.
- **Removed helpers:** `Context::request_repaint_after_at_least_for` is replaced by upstream's
  `request_repaint_after_for`, and `WidgetHits` is no longer exported.
- **Software renderer:** screenshots and the viewport commands for cut, copy and paste are not
  supported. They are now logged instead of being ignored silently.

## 0.36.1-clearcpu.1 - 2026-12-22

First release as a separate repository, based on egui 0.36.1. The fork was developed inside
[TaskMan](https://github.com/aufkrawall/taskman) before.

### New

- **CPU renderer:** `eframe::Renderer::Software` (feature `software`) draws without a GPU, driver
  or shader compiler and repaints only the regions that changed. It supports the root viewport
  only.
- **Sub-pixel text:** ClearType-style text through `TextOptions::subpixel`, on the CPU renderer
  and on `egui-wgpu` devices with dual-source blending. Off by default.
- **Text weight by polarity:** `FontColorTransferFunction::PolarityGamma` keeps light-on-dark and
  dark-on-light grayscale text equally strong, in all three renderers.
- **Modal windows:** `Window::modal` blocks the UI behind a window and keeps keyboard focus
  inside it.
- **Menu key:** `Key::ContextMenu`, and popups that stay open when opened from the keyboard.
- **Label selection:** apps can read the selected label text and select a whole label.
- **AccessKit parents:** custom-painted widgets can set their accessibility parent.

### Improved

- **Mouse movement and scrolling:** repaints follow the display refresh rate instead of the event
  rate of the mouse.
- **Wheel scrolling:** a notch ends cleanly within 0.1 s instead of trailing off.
- **Window start with wgpu:** the window appears before the pipelines are compiled.
- **Hidden windows with wgpu:** surfaces are released at once and the device after 10 seconds.
- **GPU memory with wgpu:** smaller allocations and descriptor heaps, and buffers that shrink
  again.

### Fixed

- **Stuck mouse button:** a button is released, without a click, when the window loses focus or
  the mouse capture.
- **Frozen or blank windows with wgpu:** lost, zero-sized and timed-out surfaces recover.
- **Start in the tray:** a window the app hides in its first frame is no longer revealed.
- **Text selection:** right-clicking no longer clears it.
- **Text cursor:** it is visible immediately when a field gains focus.
- **Lists behind popups:** they no longer scroll while a popup is used.
- **Wayland CPU load:** the event loop no longer spins while waiting for a frame.

### Changed

- **Raw mouse motion:** eframe no longer registers for raw input, so
  `PointerState::motion()` stays `None` on Windows and X11.
- **`egui_wgpu::RenderState::renderer`:** it is now a method that returns an `Option`, because
  the renderer is created on first use.
- **Font atlas:** its width is limited to 2048 texels.
