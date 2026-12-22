# Recent Log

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
