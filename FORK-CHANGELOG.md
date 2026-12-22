# Fork changelog

Changes of this fork relative to upstream egui. Upstream's own changes are in
[CHANGELOG.md](CHANGELOG.md). Tags are named `<egui release>-clearcpu.<n>`.

## Unreleased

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
