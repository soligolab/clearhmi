"""Tests of scripts/inverter/da_solarman.py: the history groups of a recipe
(18-12-2026, plan docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md,
phase P9).

Run: python3 -I tests/python/test_da_solarman.py
No network and no solarman definition: a small one is written here.
"""

import contextlib
import importlib.util
import io
import sys
import types
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
try:
    import yaml  # noqa: F401  (the script imports it at the top)
except ImportError:  # the functions under test do not use it
    sys.modules["yaml"] = types.ModuleType("yaml")
SPEC = importlib.util.spec_from_file_location("da_solarman", REPO / "scripts" / "inverter" / "da_solarman.py")
ds = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ds)

DEFINITION = {
    "requests": [{"start": 0x0200, "end": 0x0210, "mb_functioncode": 3}],
    "parameters": [{
        "group": "x",
        "items": [
            {"name": "PV Power", "rule": 1, "registers": [0x0200], "scale": 1, "uom": "W"},
            {"name": "Grid Power", "rule": 2, "registers": [0x0201], "scale": 1, "uom": "W"},
            {"name": "Raw Thing", "rule": 1, "registers": [0x0202], "scale": 1},
        ],
    }],
}
SOURCE = {"progetto": "p", "url": "u", "file": "f", "commit": "c", "licenza": "Apache-2.0"}


def recipe(**more):
    r = {
        "id": "acme/_x",
        "descrizione": ["it", "en"],
        "sorgente": SOURCE,
        "percorso": "ricetta.yaml",
        "punti": {
            "PV Power": {"nome": "pv_power", "gruppo": "main"},
            "Grid Power": {"nome": "grid_power", "gruppo": "main"},
        },
        "aggiunti": [{"nome": "status", "indirizzo": 0x0200, "accesso": "r", "gruppo": "main", "history": False}],
    }
    r.update(more)
    return r


class HistoryGroupsTest(unittest.TestCase):
    def test_the_groups_of_the_recipe_get_history_and_the_others_do_not(self):
        out = ds.converti(DEFINITION, recipe(history_groups=["main"]))
        by_name = {r["nome"]: r for r in out["registri"]}
        self.assertIs(by_name["pv_power"]["history"], True)
        self.assertIs(by_name["grid_power"]["history"], True)
        # An added point follows its group, whatever it says.
        self.assertIs(by_name["status"]["history"], True)
        self.assertNotIn("history", by_name["raw_thing"])
        # The key comes right after the group, or after `predefinito`.
        keys = list(by_name["pv_power"])
        self.assertEqual(keys[keys.index("gruppo") + 1], "history")

    def test_without_history_groups_nothing_changes(self):
        out = ds.converti(DEFINITION, recipe())
        self.assertFalse(any(r.get("history") for r in out["registri"]))

    def test_a_group_that_no_point_has_stops_the_conversion(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as e:
            ds.converti(DEFINITION, recipe(history_groups=["mian"]))
        self.assertIn("mian", str(e.exception.code))

    def test_a_group_after_predefinito(self):
        out = ds.with_history([{"nome": "a", "gruppo": "diagnostics", "predefinito": False}], ["diagnostics"])
        self.assertEqual(list(out[0]), ["nome", "gruppo", "predefinito", "history"])


if __name__ == "__main__":
    unittest.main()
