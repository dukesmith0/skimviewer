"""Checks the kernel against the generated models' known answers, and against bad input.

    python benchmarks/kernel_check.py [path/to/skimview-kernel.exe]
"""
import json, shutil, subprocess, sys, tempfile, unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODELS = ROOT / "benchmarks/generated"
KERNEL = ROOT / "target/kernel/skimview-kernel.exe"
LARGE = {"plate_5000_holes.step", "screws_10000.step", "bodies_1000_unique.step"}


def bench(file, *args):
    return subprocess.run([KERNEL, "bench", file, *args], capture_output=True, timeout=60)


def size(envelope):
    return [high - low for low, high in zip(*envelope)]


class KnownAnswers(unittest.TestCase):
    def test_generated_models(self):
        for name, want in json.loads((MODELS / "expected.json").read_text()).items():
            if name in LARGE:
                continue
            for repair in ("light", "full"):
                with self.subTest(name, repair=repair):
                    run = bench(MODELS / name, "--repair", repair)
                    self.assertEqual(run.returncode, 0, run.stderr)
                    got = json.loads(run.stdout)
                    self.assertEqual(got["failed_faces"], 0)
                    self.assertGreater(got["triangles"], 0)
                    for key in ("bodies", "unique_bodies", "faces"):
                        if key in want:
                            self.assertEqual(got[key], want[key], key)
                    for g, w in zip(size(got["envelope"]), want["envelope_mm"], strict=True):
                        self.assertAlmostEqual(g, w, delta=1e-6)


class BadInput(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.dir)

    def assert_clean_error(self, path):
        run = bench(path)
        self.assertEqual(run.returncode, 2, run)
        self.assertEqual(run.stdout, b"")
        self.assertIn(b"error:", run.stderr)

    def test_missing_empty_and_not_step(self):
        self.assert_clean_error(self.dir / "missing.step")
        for name, data in {"empty.step": b"", "text.step": b"hello\n" * 100, "binary.step": bytes(range(256)) * 50}.items():
            (self.dir / name).write_bytes(data)
            with self.subTest(name):
                self.assert_clean_error(self.dir / name)

    def test_truncated_never_crashes(self):
        whole = (MODELS / "nested_boxes.step").read_bytes()
        for percent in (10, 50, 90):
            with self.subTest(percent):
                path = self.dir / "cut.step"
                path.write_bytes(whole[: len(whole) * percent // 100])
                self.assertIn(bench(path).returncode, (0, 2))

    def test_unicode_and_spaces_in_path(self):
        path = self.dir / "Teil größe 部品.step"
        shutil.copy(MODELS / "block.step", path)
        self.assertEqual(bench(path).returncode, 0)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        KERNEL = Path(sys.argv.pop(1)).resolve()
    unittest.main()
