"""Offline checks for the embedded AC Python app. No game or shared mapping needed."""
import ast
import math
from pathlib import Path
import runpy
import struct
import sys
import types
import unittest
from unittest.mock import patch


APP = Path(__file__).resolve().parents[1] / "assetto-corsa/apps/python/Ovelair/Ovelair.py"


class AcPluginTest(unittest.TestCase):
    def setUp(self):
        self.page = bytearray(2612)
        self.states = {
            "WorldPosition": (12, 0, 3), "NormalizedSplinePosition": 0.125,
            "SlipAngle": (0.25, 0.5, -0.125, 0.125), "SlipRatio": (0, 0.5, -0.5, 0),
            "LapCount": 5, "LapInvalidated": 1,
        }
        def read(car, key):
            if car == 2 and key == "WorldPosition":
                return (16, 0, 8)
            val = self.states[key]
            if isinstance(val, Exception):
                raise val
            return val
        self.errors = []
        ac = types.SimpleNamespace(getCarsCount=lambda: 3, isConnected=lambda n: n != 1,
                                   getCarState=read, log=self.errors.append)
        cs = types.SimpleNamespace(**{key: key for key in self.states})
        with patch.dict(sys.modules, {"ac": ac, "acsys": types.SimpleNamespace(CS=cs)}):
            self.app = runpy.run_path(str(APP))
        with patch.object(self.app["mmap"], "mmap", return_value=self.page) as mapping:
            self.assertEqual(self.app["acMain"](1), "Ovelair")
            mapping.assert_called_once_with(-1, 2612, r"Local\Ovelair_AC_v2")

    def test_wire_layout_and_skipped_disconnected_car(self):
        ast.parse(APP.read_text(encoding="utf-8"), feature_version=(3, 3))
        self.app["acUpdate"](0)
        self.assertEqual(struct.unpack_from("<Iiii4f4f", self.page),
                         (1, 2, 5, 1, 0, 0.5, -0.5, 0, 0.25, 0.5, -0.125, 0.125))
        self.assertEqual(struct.unpack_from("<i4f", self.page, 68), (2, 16, 0, 8, 0.125))
        self.assertEqual(struct.unpack_from("<I", self.page, 2608), (1,))
        self.assertFalse(self.errors)

    def test_missing_optional_signals_leave_positions_and_other_wheels_live(self):
        self.states.update(SlipRatio=(0, None, -0.5, 0), SlipAngle=RuntimeError("missing"),
                           LapInvalidated=None, NormalizedSplinePosition=None)
        self.app["acUpdate"](0)
        self.assertEqual(struct.unpack_from("<Iiii", self.page), (1, 2, 5, -1))
        self.assertEqual(struct.unpack_from("<i3f", self.page, 68), (2, 16, 0, 8))
        self.assertEqual(struct.unpack_from("<f", self.page, 24), (-0.5,))
        for at in (20, 32, 36, 40, 44, 64, 84):
            self.assertTrue(math.isnan(struct.unpack_from("<f", self.page, at)[0]))
        self.assertTrue(self.errors)


if __name__ == "__main__":
    unittest.main()
