#!/usr/bin/env python3
"""Quality gate for the crates the clearcpu fork changes.

Runs fmt, clippy and the tests; see llm-wiki/build.md. Upstream's demo, plot and example
crates are left out on purpose: the fork does not change them.

    python scripts/check_fork.py          # check
    python scripts/check_fork.py --fix    # format, then check
"""

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES = [
    "emath",
    "ecolor",
    "epaint",
    "epaint_default_fonts",
    "egui",
    "egui-winit",
    "egui_glow",
    "egui-wgpu",
    "eframe",
    "egui_software",
]
# `software` is not a default feature of eframe, so it needs its own build.
SOFTWARE = [
    "-p",
    "eframe",
    "--no-default-features",
    "--features",
    "accesskit,default_fonts,software,wayland,x11",
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--fix", action="store_true", help="format instead of checking the format")
    args = parser.parse_args()

    cargo = shutil.which("cargo") or shutil.which("cargo", path=str(Path.home() / ".cargo" / "bin"))
    if cargo is None:
        print("cargo not found; install Rust with rustup", file=sys.stderr)
        return 1
    # The rustup shims are next to cargo; cargo itself has to find them too.
    env = dict(os.environ, PATH=os.pathsep.join([str(Path(cargo).parent), os.environ["PATH"]]))

    crates = [arg for name in CRATES for arg in ("-p", name)]
    deny = ["--", "-D", "warnings"]
    steps = [
        ("format", ["fmt", *crates] + ([] if args.fix else ["--", "--check"])),
        ("clippy", ["clippy", *crates, "--all-targets", *deny]),
        ("clippy, software renderer", ["clippy", *SOFTWARE, "--all-targets", *deny]),
        # The GPU tests of these two are run by hand, so make sure that they still build.
        ("clippy, egui_kittest", ["clippy", "-p", "egui_kittest", "--all-features", "--all-targets", *deny]),
        (
            "clippy, egui_glow",
            ["clippy", "-p", "egui_glow", "--features", "winit,wayland,x11", "--all-targets", *deny],
        ),
        ("tests", ["test", "--no-fail-fast", *crates]),
        ("tests, software renderer", ["test", "--no-fail-fast", *SOFTWARE]),
    ]
    failed = []
    for name, command in steps:
        print(f"==> {name}: cargo {' '.join(command)}", flush=True)
        if subprocess.run([cargo, *command], cwd=ROOT, env=env).returncode != 0:
            failed.append(name)

    if failed:
        print(f"FAILED: {', '.join(failed)}", file=sys.stderr)
        return 1
    print("fork gate: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
