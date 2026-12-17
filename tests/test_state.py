"""Run with: python -m unittest discover -s tests (no Home Assistant needed)."""

import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location(
    "bt_state",
    pathlib.Path(__file__).parent.parent / "custom_components" / "bt_presence" / "state.py",
)
state = importlib.util.module_from_spec(spec)
spec.loader.exec_module(state)

DEVICE = {"address": "AA:BB:CC:DD:EE:FF", "name": None, "state": None, "rssi": None, "last_seen": None}
SETTINGS = {"preset": "balanced", "presets": ["often", "balanced"], "scan_timeout": 60}
SNAPSHOT = {"devices": [DEVICE], "settings": SETTINGS, "scanning": False}


class ApplyEventTest(unittest.TestCase):
    def setUp(self):
        self.data = state.snapshot_to_data(SNAPSHOT)

    def test_snapshot_is_indexed_by_address(self):
        self.assertEqual(self.data["devices"], {DEVICE["address"]: DEVICE})
        self.assertFalse(self.data["scanning"])

    def test_snapshot_event_replaces_everything(self):
        other = {**DEVICE, "address": "11:22:33:44:55:66"}
        new = state.apply_event(self.data, {"type": "snapshot", **SNAPSHOT, "devices": [other]})
        self.assertEqual(list(new["devices"]), ["11:22:33:44:55:66"])

    def test_device_update_does_not_mutate_the_old_data(self):
        home = {**DEVICE, "state": "home", "rssi": -60}
        new = state.apply_event(self.data, {"type": "device_update", "device": home})
        self.assertEqual(new["devices"][DEVICE["address"]]["state"], "home")
        self.assertIsNone(self.data["devices"][DEVICE["address"]]["state"])

    def test_settings_and_scanning(self):
        settings = {**SETTINGS, "preset": "never"}
        new = state.apply_event(self.data, {"type": "settings_update", "settings": settings})
        self.assertEqual(new["settings"]["preset"], "never")
        new = state.apply_event(new, {"type": "scanning", "scanning": True})
        self.assertTrue(new["scanning"])

    def test_unknown_event_is_ignored(self):
        self.assertIsNone(state.apply_event(self.data, {"type": "future_thing"}))


if __name__ == "__main__":
    unittest.main()
