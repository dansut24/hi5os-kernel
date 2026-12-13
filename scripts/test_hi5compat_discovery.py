import unittest
from types import SimpleNamespace as N
from pathlib import Path
from hi5compat_discovery import import_rows, summarize, runtime_names

class DiscoveryTests(unittest.TestCase):
    def test_static_delay_and_ordinal(self):
        entry = lambda dll, *symbols: N(dll=dll, imports=symbols)
        pe = N(DIRECTORY_ENTRY_IMPORT=[entry(b"KERNEL32.DLL", N(name=b"CreateFileW", ordinal=None))],
               DIRECTORY_ENTRY_DELAY_IMPORT=[entry(b"USER32.dll", N(name=None, ordinal=17))])
        self.assertEqual(list(import_rows(pe)), [
            ("static", "kernel32.dll", "CreateFileW", None),
            ("delay", "user32.dll", None, 17)])
    def test_dedup_by_application_not_slots(self):
        base = dict(machine="0x8664", dll="kernel32.dll", symbol="CreateFileW", kind="static")
        rows = [dict(base, app="a", binary="one.exe"), dict(base, app="a", binary="two.dll"),
                dict(base, app="b", binary="one.exe"), dict(base, app="b", binary="one.exe")]
        a = summarize(rows, {"CreateFileW"})[0]
        self.assertEqual((a["app_count"], a["binary_count"], a["slots"], a["status"]), (2,3,4,"runtime_name_candidate"))
    def test_dll_and_architecture_not_conflated(self):
        row = dict(app="a", binary="one.exe", kind="delay", machine="0x8664", dll="a.dll", symbol="#17")
        report = summarize([row, dict(row, dll="b.dll"), dict(row, machine="0x014c")], set())
        self.assertEqual(len(report), 3)
        self.assertEqual(sum(r["status"]=="architecture_not_compared" for r in report), 1)
    def test_real_runtime_table(self):
        names, count = runtime_names(Path("src/trial.rs"))
        self.assertGreaterEqual(count, 1030)
        self.assertIn("GetDialogBaseUnits", names)

if __name__ == "__main__":
    unittest.main()
