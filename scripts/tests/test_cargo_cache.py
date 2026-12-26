"""Exercise cache maintenance only on disposable Cargo-like directories."""

import os
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import build_metrics
import cargo_cache


class CacheTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.profile = self.root / "debug"
        self.old = self.profile / "incremental" / "example-0123456789abc"
        self.new = self.old.with_name("example-0123456789def-main")
        for stamp, folder in enumerate((self.old, self.new), 1):
            folder.mkdir(parents=True)
            data = folder / "data"
            data.write_bytes(b"abc")
            os.utime(data, (stamp, stamp))
        (self.profile / ".cargo-lock").touch()

    def test_retention_and_budget(self):
        sizes, newest, _, _ = cargo_cache.inventory(self.root)
        def plan(cutoff, budget):
            return list(cargo_cache.candidates(sizes, newest, cutoff, budget))

        self.assertEqual(plan(1, 0), [])
        self.assertEqual(plan(3, 6), [])
        self.assertEqual(plan(3, 0), [self.old])
        self.assertTrue(self.old.exists())
        cargo_cache.prune(self.root, self.old, newest[self.old])
        self.assertFalse(self.old.exists())
        self.assertTrue(self.new.exists())

    def test_refuse_new_writes_and_wrong_directory(self):
        with self.assertRaises(OSError):
            cargo_cache.prune(self.root, self.profile, 10)
        (self.old / "new").touch()
        with self.assertRaises(OSError):
            cargo_cache.prune(self.root, self.old, 1)
        self.assertTrue(self.old.exists())

    def test_busy_build_blocks_cleanup(self):
        with cargo_cache.locked(self.profile):
            result = subprocess.run(
                [sys.executable, "-c",
                 "import cargo_cache as c, sys; from pathlib import Path; "
                 "c.prune(Path(sys.argv[1]), Path(sys.argv[2]), 1)",
                 str(self.root), str(self.old)],
                cwd=Path(cargo_cache.__file__).parent, capture_output=True,
            )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"locked", result.stderr)
        self.assertTrue(self.old.exists())

    def test_fast_metrics_skip_tree_scan_and_preserve_failures(self):
        with patch.object(build_metrics, "windows_counter", return_value=lambda: None):
            metrics = build_metrics.Metrics()
        with patch.object(build_metrics, "tree_bytes") as scan, patch("builtins.print") as output:
            with self.assertRaises(ValueError), metrics.stage("probe"):
                raise ValueError()
            scan.assert_not_called()
            self.assertIn("writes unavailable", output.call_args.args[0])

    def test_hardlinks_and_telemetry(self):
        (self.profile / "second").hardlink_to(self.new / "data")
        sizes, _, _, _ = cargo_cache.inventory(self.root)
        self.assertEqual(sum(sizes.values()), 6)
        self.assertEqual(build_metrics.tree_bytes(self.root), 9)
        self.assertEqual(build_metrics.delta(None, 0), "unavailable")
        self.assertEqual(build_metrics.delta(2**20, 0), "-1.00 MiB")


if __name__ == "__main__":
    unittest.main()
