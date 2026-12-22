# Recent Log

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
- Next: move to a newer egui release, and carry the winit patches in their own fork.
