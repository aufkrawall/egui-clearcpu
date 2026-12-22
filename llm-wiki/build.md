# Build, Test and Release

Last verified: 2026-12-22

## Gate

`python scripts/check_fork.py` runs the same steps locally and in CI:

1. `cargo fmt --check` for the crates below
2. `cargo clippy --all-targets` for them, then `egui_software` with `-D warnings`
3. clippy for eframe with only the software renderer
4. the tests for the same two builds

Crates: `emath`, `ecolor`, `epaint`, `epaint_default_fonts`, `egui`, `egui-winit`, `egui_glow`,
`egui-wgpu`, `eframe`, `egui_software`. `--fix` formats instead of checking.

Clippy warnings outside `egui_software` are printed but do not fail the gate. The software build
has its own steps because `software` is not a default feature. It uses the feature list
`accesskit,default_fonts,software,wayland,x11`, without the wgpu backend.

## Manual GPU suite

Compares `egui-wgpu` with `egui_software` on real hardware. The tests are ignored by default and
fail, rather than skip, when the variable or a D3D12/Vulkan adapter with dual-source blending is
missing.

```
CLEARCPU_RUN_GPU_TESTS=1 cargo test -p egui_kittest --features wgpu --test subpixel_text -- --ignored --test-threads=1 --nocapture
```

`CLEARCPU_GPU_BACKEND=dx12|vulkan` narrows the run. `CLEARCPU_PARITY_DUMP=<dir>` keeps both images
of a failing case. WSL cannot run it: its Vulkan driver has no dual-source blending.

## CI

`.github/workflows/clearcpu.yml` runs the gate on Windows and Linux for pushes to `clearcpu` and
for pull requests. Upstream's workflows are kept as they are to avoid rebase conflicts, but they
are meant for upstream (web demo deployment, labels, snapshots) and should stay disabled in this
repository's Actions settings.

## Images and Git LFS

Upstream keeps its snapshot images in Git LFS. They are not needed to build or to run the gate.
`GIT_LFS_SKIP_SMUDGE=1` avoids downloading them.

A repository that is not a GitHub fork of egui cannot accept pushes with these pointer files,
because GitHub looks for the objects in that repository's own LFS store. That is why the fork has
to stay a real GitHub fork.

## Release

1. The gate passes on Windows and Linux.
2. In `FORK-CHANGELOG.md`, move the unreleased entries under `<egui release>-clearcpu.<n>`, and
   set that tag in the README notice.
3. Commit, run the secret checks, tag the commit and push branch and tag.

`<n>` starts at 1 for every egui release. Published tags are never moved.

## Use from another project

The README shows the `[patch.crates-io]` block. `egui_software` is only needed as a direct
dependency when an app uses the painter itself; take it from the same tag. `cargo tree -d` must
show no egui crate twice.

To work on both sides at once, point the patch at a local checkout with an uncommitted
`--config 'patch.crates-io.egui.path="..."'` or a `.cargo/config.toml` above both checkouts.
Building with `--locked` in CI makes sure such an override is not committed by accident.
