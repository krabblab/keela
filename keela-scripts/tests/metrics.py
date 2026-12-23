"""The metrics report counts what a checkout holds, including nothing."""

from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / 'keela-scripts/metrics.sh'


class MetricsTests(unittest.TestCase):
    def report(self, rust):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)

            (root / 'Cargo.toml').write_text('[workspace]\n', encoding='utf-8')
            (root / 'keela-scripts').mkdir()
            (root / 'lib.rs').write_text(rust, encoding='utf-8')

            return subprocess.run(
                ['bash', str(SCRIPT), '--root', str(root)],
                capture_output=True, text=True, timeout=30,
            )

    def test_a_checkout_without_tests_reports_zero(self):
        result = self.report('pub fn name() {}\n')

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('[INFO] Tests: 0.', result.stdout)

    def test_each_test_attribute_counts_once(self):
        result = self.report('#[test]\nfn a() {}\n\n#[tokio::test]\nasync fn b() {}\n')

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('[INFO] Tests: 2.', result.stdout)


if __name__ == '__main__':
    unittest.main()
