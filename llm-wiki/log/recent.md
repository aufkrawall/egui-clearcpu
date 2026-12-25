# Recent Log

## 2026-12-25 - Review fixes for damage history, additive blending, and AccessKit atomics (0.38.1-clearcpu.7)

- `egui_software/src/damage.rs`: allocate/pop the recycled history slot from `history_pool` before
  ORing `missing_frames` and trim `history` after `push_front`, fixing dropped oldest-frame deltas
  at `buffer_age == MAX_BUFFER_AGE`; cap `coalesce_dirty_rects` pairwise merging at 64 strips to
  prevent cubic blowup on scattered frames.
- `egui_software/src/span.rs`: check `(r | g | b | a) == 0` instead of `a == 0` so additive
  premultiplied colors (`Color32::from_rgb_additive`) and additive texels blend identically to
  `raster::blend_over`; add coordinate/UV/stroke-width bounds guards to `fast_textured_rect`,
  `blit_textured_rect`, and `fast_rect_interior_split`.
- `egui/src/context.rs`: update `accesskit_enabled` / `accesskit_ever_enabled` inside the
  `Context` write lock with `Release`/`Acquire` ordering so concurrent enable/disable calls cannot
  reorder them.

## 2026-12-25 - CPU renderer fast paths, damage coalescing, text/epaint/wgpu overhead (0.38.1-clearcpu.6)

- `egui_software`: replaced the all-or-nothing `rects.len() > 6` damage-rect cliff with greedy
  min-waste pairwise merging (with overlap absorption for strict disjointness, `MAX_DIRTY_RECTS = 12`);
  bit-packed tile dirty flags and recycled `history` buffers; added leading-opaque clear elision;
  added fast paths for axis-aligned integer-width `LineSegment`s, axis-aligned non-atlas textured
  rects (1:1 + scanline-hoisted), and rounded/stroked rect interior splits (disjoint interior
  `span::fill` + tiny corner/border clips); removed remaining libm `round`/`floor`/`ceil` calls via
  `math.rs`; cached `Tessellator` and scratch vecs on `Painter`; added 4-pixel SWAR integer span
  blending (fixing `(v + 127)` vs `(v + 128)` rounding in `div_255`) shared with translucent uniform
  triangles; hoisted curve lookups per color run and specialized opaque/achromatic LCD & integer
  grayscale text blitting.
- `epaint` + `egui`: zero-`Vec<LayoutSection>` `GalleyCache::layout_simple` hit path; per-thread
  `RasterScratch` reusing `vello_cpu::RenderContext`/`Pixmap`/`Resources`/`BezPath` and direct
  stride-4 RGBA alpha LCD filtering (`filter_rgba_alpha_row`); atomic fast-path on `Context` for
  AccessKit checks when AccessKit is disabled.
- `egui-wgpu`: moved `egui.wgsl` `create_shader_module` inside `side_by_side` (now 2-way) and made
  `clear.wgsl` pipeline compilation lazy on first `Primitive::Clear`.
- Left out: multithreaded band rasterization in `egui_software` (more total CPU energy and sync
  complexity than single-threaded software paint warrants once fast paths land).

## 2026-12-24 - text matches DirectWrite (0.38.1-clearcpu.5)

- The old blend was fitted by eye, and the GPU needed an announced background for it. Microsoft has
  published the real formula in Windows Terminal. It replaces both the LCD blend and the grayscale
  exponents.
- Checked against Direct2D with TaskMan's options and Segoe UI Variable, 11-31 px at 80-300 %, both
  themes, 308 cases: 6-23 of 255 RMS, and 0.98-1.03 of its ink. Before, 24-56 and 0.98-1.19.
- Checked against FreeType with cairo, Adwaita Sans, 84 cases: 1-6 RMS where cairo's baseline is on a
  whole pixel. Elsewhere cairo shifts the text vertically by a quarter or half pixel. The fork does
  not, so 20-58 are left.
- With the right blend and positions, `vello_cpu`'s curve tolerance made up a quarter of the RMS error
  that was left in LCD text and half of it in grayscale text.
- Tried without gain: skrifa's newer ClearType scaler, the LCD hinting mode for grayscale text.
- The Glow shader is compared too, in 192 cases (GLSL 1.20 and 1.40): at most 3 of 255 off. The new
  test fails without the correction, with other colour weights, and with another contrast fade.
- Not measured: other GPUs than NVIDIA, a real Linux desktop, macOS, OpenGL ES.

## 2026-12-24 - faster shaders, preparing a hidden window (0.38.1-clearcpu.4)

- Time to show a window after 10 s in the background (D3D12): device 44 to 90 ms, pipelines 120 to
  180 ms, the rest 10 ms (FORK.md #16). FXC spent half of the pipeline time on the manual texture
  filter, which only snapshot tests use, and compiled one pipeline after the other.
- An idle device with its pipelines keeps 32 MB of video memory and 5 to 30 MB of private memory, so it
  is still released after 10 s. `Frame::prepare_to_show` brings it back early instead.
- Not used: a cache for the compiled shaders. wgpu has none for D3D12, and its own cache belongs to the
  device. Passing DXBC ourselves needs a second set of shaders.

## 2026-12-24 - faster resizing, less memory while hidden, cheaper faded text

- CPU renderer on Windows: one DIB for several steps of a resize, and none 10 s after hiding (FORK.md
  #13, #16). Measured on a Ryzen 7 5700X with a 2241 x 1680 buffer: new buffer, first fill and free
  1.83 ms, refill 0.32 ms.
- Text is faded by its opacity factor (#24). Before, disabled texts were new galleys on every frame.
- Looked at and left alone: painting only what moved during a resize. The panel backgrounds hash with
  their full size and the text with its clip rect, so nearly every tile changes; hashing per tile
  would be needed first.
- Resizing, hiding and restoring were checked by hand in TaskMan on Windows.

## 2026-12-22 - wgpu 31 (0.38.1-clearcpu.3)

- Upstream has not moved yet, so this is a patch of its own (#0). It took the place of the recursion
  limit, which was tested without: no lint with Rust 1.95 and nightly 1.103.
- Not updated, because upstream holds them back for a reason given in `Cargo.toml`: harfrust, skrifa,
  vello_cpu, fontique, resvg. `windows` has to stay at the version of `wgpu-hal`.

## 2026-12-22 - smaller patches (0.38.1-clearcpu.2)

- Looked at every patch: is it still needed, and is there less to carry for the same result? None could
  be dropped without losing something that TaskMan uses, except for the GPU memory patch.
- Lines added to upstream's own files: 8,446 before, 3,539 now. All code with new files: 18,977 before,
  15,900 now.
- `Renderer` compiles late by itself. That made the shared `OnceLock`, the bookkeeping around it and the
  changes to the web painter, the demo and `egui_kittest` unnecessary.
- The wheel had its own event buffer, a separate zoom delta and a frame cap. None of them was needed.
  Old and new version gave the same scrolling and the same repaint delays in 72,000 frames of random
  wheel and touchpad input, with late frames and all refresh rates from 60 to 240 Hz.
- Rejected: removing the early reveal. It hides 60 ms of compiling in normal starts and 330 ms in the
  first one.
- Also checked: GPU suite with D3D12 and Vulkan, and a window with D3D12 that was hidden and restored.

## 2026-12-22 - rebase onto upstream main (74e4dac7a, after 0.38.1)

- Dropped, because upstream has an equivalent now: the Menu key (`Key::Menu`), waiting instead of
  polling for a requested redraw, and the cleanup of compiler lints except for the recursion limit.
- Smaller: the pointer-move query (only `Context::hit_test_last_pass` is left), the label selection
  (upstream collects the text itself) and the LCD patch (no glyph buffer reuse; upstream reworked
  its rasterizer).
- Upstream also changed these areas, but does not cover the fork's case: hidden windows, surface
  recovery, Wayland frame callbacks, raw mouse motion, touchpad scrolling. The patches were merged
  with that code.
- `glow_integration.rs` and `software_integration.rs` follow upstream's `PassMode`. Two bugs of the
  old glow patch were found on the way; see `FORK-CHANGELOG.md`.
- Checked: every topic commit builds, the gate, a Linux type check, and the GPU suite on
  Windows with D3D12 and Vulkan. Not run: the Wayland and X11 measurements, macOS.

## 2026-12-22 - split out of TaskMan

- The fork used to be vendored in TaskMan as `vendor/egui` (git subtree, squashed), where fork and
  app changes often shared a commit. It was rebuilt as one commit per topic on egui 0.36.1.
  Every topic commit builds on its own.
- The code matches TaskMan's `vendor/egui` at `7cfcaa52`. Differences: wording in comments, the
  names of the manual GPU suite's variables (`TASKMAN_*` became `CLEARCPU_*`), and the author
  field of `egui_software`.
- The 230 LFS pointer files that TaskMan had to delete are back. TaskMan's notes said upstream's
  LFS objects were gone. The one checked is served by upstream's store. A push to an
  unrelated repository fails anyway, because GitHub checks that repository's own store.
- Next: carry the winit patches in their own fork.
