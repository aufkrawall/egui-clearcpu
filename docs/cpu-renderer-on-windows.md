# The CPU renderer in Windows apps

What an app has to do, and what it should avoid, so that `eframe::Renderer::Software` looks good and
runs smoothly on Windows. How the renderer works is described in
[llm-wiki/render-pipeline.md](../llm-wiki/render-pipeline.md).

## Nothing to do

- **Tearing:** Every frame reaches the window in one step, through a swap chain of WARP, the
  part of Windows that runs Direct3D on the CPU. No manifest and no setting is needed.
- **Frame rate:** Repaints follow the refresh of the monitor that the window is on.
  `NativeOptions::vsync` has no effect.
- **CPU cores:** Large changes are painted by up to four threads, small ones by the UI thread.
- **DPI:** winit makes the process aware of the DPI of each monitor. Do not declare something else in
  a manifest, or Windows scales the window and blurs the text.

## Set up

```rust
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Software,
        ..Default::default()
    };
    eframe::run_native(
        "My app",
        options,
        Box::new(|cc| {
            cc.egui_ctx.all_styles_mut(|style| {
                let text = &mut style.visuals.text_options;
                text.color_transfer_function = egui::epaint::FontColorTransferFunction::AtBlend;
                text.subpixel = egui::epaint::text::SubpixelMode::Rgb; // if ClearType is on, see below
            });
            Ok(Box::<MyApp>::default())
        }),
    )
}
```

The default features of `eframe` include a GPU renderer. This leaves it out:

```toml
[dependencies.eframe]
version = "0.38.1"
default-features = false
features = ["accesskit", "clipboard", "default_fonts", "links", "software", "system_fonts"]
```

Build it with optimizations, also during development. An unoptimized renderer is many times slower.
This is enough for the dependencies:

```toml
[profile.dev.package."*"]
opt-level = 3
```

## Text like in other Windows apps

egui does not read the settings of Windows, so the app has to. Without that, text is smoothed in
grayscale, which is right on every display.

| Field of `TextOptions` | Where Windows has it |
| --- | --- |
| `subpixel` | `Rgb` or `Bgr`, see below. Otherwise `Off` |
| `text_gamma` | `IDWriteRenderingParams::GetGamma` |
| `text_contrast` | `IDWriteRenderingParams::GetEnhancedContrast` |
| `cleartype_level` | `IDWriteRenderingParams::GetClearTypeLevel` |
| `text_grayscale_contrast` | `IDWriteRenderingParams1::GetGrayscaleEnhancedContrast` |

Turn on `subpixel` only if all of this is true:

- `SystemParametersInfoW` returns a value other than 0 for `SPI_GETFONTSMOOTHING`, and
  `FE_FONTSMOOTHINGCLEARTYPE` for `SPI_GETFONTSMOOTHINGTYPE`.
- `IDWriteRenderingParams::GetPixelGeometry` returns RGB or BGR, and not flat.
- `GetSystemMetrics(SM_REMOTESESSION)` is 0. Remote sessions scale and compress the picture, which
  makes the colored edges visible.

## Smooth scrolling and animations

Painting is spread over several cores, but the UI code is not. At 240 Hz, both have to be done within
4.2 ms. Painting and showing a scrolled window that fills a 4K display already takes about 3 ms of that
on a Ryzen 7 5700X, so little is left for the UI code.

- **Only build the rows that are visible:** `ScrollArea::show_rows`, or `TableBody::rows` of
  `egui_extras`. egui otherwise does the layout of all rows in every frame.
- **Do not wait in the UI code:** Read files, call drivers and sort long lists on another thread, or
  once and not in every frame.
- **Animate by egui's clock:** `ctx.animate_bool` and `ctx.input(|i| i.time)` follow the refresh of the
  display. `Instant::now()` also contains how late the frame started, which looks uneven.

## No load without a reason

- **Request a repaint only when something changes.** `ctx.request_repaint()` in every frame keeps a
  core busy. For a clock or a graph, use `ctx.request_repaint_after(…)`. Another thread calls
  `ctx.request_repaint()` when it has something new.
- **Areas that stay the same cost almost nothing:** Only changed tiles of 64x64 pixels are painted. So
  prefer a small spinner to an effect that covers the window.
- **Work for a hidden window belongs in `App::logic`.** `App::ui` does not run while the window is
  hidden or minimized.

## Transparent windows

Set `ViewportBuilder::with_transparent(true)` before opening the window. Check
`CreationContext::integration_info.transparent_surface` before applying a backdrop.
On success the CPU renderer sends premultiplied pixels to a DirectComposition visual.
Use a transparent clear color and paint opaque panels behind dense text. A
`Shape::Clear` can also expose a region inside a painted panel. LCD text works even
on translucent controls over opaque pixels. Edges over the backdrop use grayscale.

## What does not work

- **GDI in egui's window:** `BitBlt` and other GDI functions have no effect on it, because it has a swap
  chain. Show a picture as an egui texture instead, or in a window of its own.
- **`egui::PaintCallback`:** It needs a GPU renderer and is skipped.

## Find out why it is slow

`eframe::software_frame_stats_take()` returns the number of frames since the last call, and how long
the UI code, painting and showing them took:

- **Many frames without any input:** something requests repaints.
- **`pass_ns_sum` is high:** the UI code takes long, usually because of a long list.
- **`dirty_tiles` is close to `total_tiles`:** something changes the whole window in every frame.

Tearing cannot be seen in screenshots of the app itself. Record the screen with the desktop
duplication API, from another process.
