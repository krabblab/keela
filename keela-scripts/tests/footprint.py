"""The footprint gate fails exactly when a budget is broken."""

import importlib.util
from pathlib import Path
import unittest


ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location('footprint', ROOT / 'keela-scripts/footprint.py')
footprint = importlib.util.module_from_spec(SPEC)

SPEC.loader.exec_module(footprint)

RESULT = {
    'system': 'Linux aarch64', 'size_bytes': 2_340_000, 'startup_ms': 4.2, 'slowest_ms': 9.0,
    'first_ms': 12.5, 'memory_bytes': 9_800_000, 'pack_ms': 21.0, 'runtime_build_s': 80,
}


class Footprint(unittest.TestCase):
    def test_a_small_and_quick_program_passes(self):
        self.assertEqual(footprint.broken(RESULT), [])

    def test_a_large_or_slow_program_fails_with_the_reason(self):
        large = footprint.broken(RESULT | {'size_bytes': 10_000_000})
        slow = footprint.broken(RESULT | {'startup_ms': 50.0})

        self.assertEqual(large, ['10000000 bytes is over the 10000000 byte budget.'])
        self.assertEqual(slow, ['50.0 ms is over the 50 ms budget.'])

    def test_the_table_gives_every_measure_with_its_unit(self):
        text = footprint.table(RESULT)

        self.assertIn('| Executable size | 2.3 MB |', text)
        self.assertIn('| Startup, median | 4.2 ms |', text)
        self.assertIn('| Memory | 9.8 MB |', text)


if __name__ == '__main__':
    unittest.main()
