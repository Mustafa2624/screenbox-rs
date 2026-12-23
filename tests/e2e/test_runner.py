"""Unit tests for the E2E runner's parsing and case definitions.

These run without a display or a built binary, so `scripts/ci.sh` can execute them on a
headless CI runner.
"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import runner  # noqa: E402


class MarkerParsingTest(unittest.TestCase):
    def test_simple_marker(self) -> None:
        parsed = runner.parse_marker("SBX_E2E first_frame ms=115.4")
        self.assertIsNotNone(parsed)
        event, fields = parsed
        self.assertEqual(event, "first_frame")
        self.assertEqual(fields, {"ms": "115.4"})

    def test_marker_without_fields(self) -> None:
        parsed = runner.parse_marker("SBX_E2E shutdown")
        self.assertEqual(parsed, ("shutdown", {}))

    def test_many_fields(self) -> None:
        parsed = runner.parse_marker("SBX_E2E frame n=61 fps=59.8 p50=16.71 p95=18.22 max=24.10")
        event, fields = parsed
        self.assertEqual(event, "frame")
        self.assertEqual(fields["n"], "61")
        self.assertEqual(fields["p95"], "18.22")

    def test_percent_decoding(self) -> None:
        parsed = runner.parse_marker("SBX_E2E action name=toggle%20sidebar")
        self.assertEqual(parsed[1]["name"], "toggle sidebar")

    def test_encoded_equals_sign(self) -> None:
        parsed = runner.parse_marker("SBX_E2E text value=a%3Db")
        self.assertEqual(parsed[1]["value"], "a=b")

    def test_rejects_non_marker_lines(self) -> None:
        self.assertIsNone(runner.parse_marker("INFO something happened"))
        self.assertIsNone(runner.parse_marker(""))
        self.assertIsNone(runner.parse_marker("SBX_E2E"))

    def test_rejects_marker_with_spaces_in_value(self) -> None:
        # A value containing a raw space would break the format; the app must encode it.
        self.assertIsNone(runner.parse_marker("SBX_E2E text value=two words"))

    def test_round_trip_through_encode(self) -> None:
        # Mirrors `e2e::encode` on the Rust side: one pass over the characters.
        def encode(value: str) -> str:
            table = {" ": "%20", "=": "%3D", "\n": "%0A", "%": "%25"}
            return "".join(table.get(ch, ch) for ch in value)

        original = "a b=c%"
        encoded = encode(original)
        self.assertEqual(encoded, "a%20b%3Dc%25")
        parsed = runner.parse_marker(f"SBX_E2E text value={encoded}")
        self.assertEqual(parsed[1]["value"], original)


class CaseValidationTest(unittest.TestCase):
    def setUp(self) -> None:
        self.cases = runner.builtin_cases()

    def test_cases_have_unique_names(self) -> None:
        names = [case.name for case in self.cases]
        self.assertEqual(len(names), len(set(names)))

    def test_every_case_has_steps(self) -> None:
        for case in self.cases:
            self.assertTrue(case.steps, f"{case.name} has no steps")
            self.assertTrue(case.description, f"{case.name} has no description")

    def test_each_step_has_exactly_one_key(self) -> None:
        for case in self.cases:
            for step in case.steps:
                self.assertEqual(len(step), 1, f"{case.name}: {step}")

    def test_gui_cases_launch_before_using_the_app(self) -> None:
        needs_app = {
            "wait_window", "wait_marker", "focus", "key", "type", "click", "click_button",
            "click_control", "keydown", "keyup", "drag",
            "scroll", "screenshot", "expect", "expect_absent", "bench", "assert_rss_below_mb", "quit",
        }
        for case in self.cases:
            launched = False
            for step in case.steps:
                kind = next(iter(step))
                if kind == "launch":
                    launched = True
                if kind in needs_app:
                    self.assertTrue(launched, f"{case.name}: {kind} before launch")

    def test_gui_cases_quit(self) -> None:
        for case in self.cases:
            kinds = [next(iter(step)) for step in case.steps]
            if "launch" in kinds:
                self.assertIn("quit", kinds, f"{case.name} launches but never quits")

    def test_cli_cases_do_not_launch(self) -> None:
        for case in self.cases:
            if "cli" in case.tags:
                kinds = [next(iter(step)) for step in case.steps]
                self.assertNotIn("launch", kinds, f"{case.name} is a CLI case but launches a window")


class ImageStatsTest(unittest.TestCase):
    """Verify the stdlib PNG decoder + text heuristic against synthetic images."""

    @staticmethod
    def _write_png(path: Path, width: int, height: int, rgb: list[bytearray]) -> None:
        import struct
        import zlib

        raw = b"".join(b"\x00" + bytes(row) for row in rgb)

        def chunk(tag: bytes, data: bytes) -> bytes:
            return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

        png = b"\x89PNG\r\n\x1a\n"
        png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        png += chunk(b"IDAT", zlib.compress(raw))
        png += chunk(b"IEND", b"")
        path.write_bytes(png)

    def test_flat_image_is_blank(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "flat.png"
            self._write_png(path, 64, 64, [bytearray([27, 27, 27] * 64) for _ in range(64)])
            stats = runner.image_stats(path)
            self.assertEqual(stats["unique_colours"], 1)
            self.assertEqual(stats["edges"], 0)
            self.assertEqual(stats["non_bg_ratio"], 0.0)

    def test_text_or_surface_creates_edges(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "text.png"
            rows = []
            for y in range(64):
                row = bytearray()
                for x in range(64):
                    # Alternating light/dark vertical stripes = high edge count.
                    row += bytes([240, 240, 240] if (x // 2) % 2 == 0 else [20, 20, 20])
                rows.append(row)
            self._write_png(path, 64, 64, rows)
            stats = runner.image_stats(path)
            self.assertGreaterEqual(stats["unique_colours"], 2)
            self.assertGreater(stats["edges"], 500)
            self.assertGreater(stats["non_bg_ratio"], 0.3)

    def test_rejects_non_png(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "not.png"
            path.write_bytes(b"not a png")
            with self.assertRaises(ValueError):
                runner.image_stats(path)


class CasesFileTest(unittest.TestCase):
    def test_load_custom_cases(self) -> None:
        import tempfile

        payload = [
            {
                "name": "custom",
                "description": "from json",
                "steps": [{"wait": 0.1}],
                "timeout": 5,
                "tags": ["unit"],
            }
        ]
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as handle:
            json.dump(payload, handle)
            path = Path(handle.name)
        try:
            cases = runner.load_cases(path)
            self.assertEqual(len(cases), 1)
            self.assertEqual(cases[0].name, "custom")
            self.assertEqual(cases[0].timeout, 5)
        finally:
            path.unlink()


class BudgetFileTest(unittest.TestCase):
    def test_budgets_file_is_valid_json(self) -> None:
        path = runner.ROOT / "tests" / "baselines" / "budgets.json"
        data = json.loads(path.read_text())
        self.assertIn("budgets", data)
        self.assertIn("idle_rss_mb", data["budgets"])

    def test_budget_values_are_positive(self) -> None:
        data = json.loads((runner.ROOT / "tests" / "baselines" / "budgets.json").read_text())
        for group, spec in data["budgets"].items():
            for key, value in spec.items():
                if isinstance(value, (int, float)):
                    self.assertGreater(value, 0, f"{group}.{key} must be positive")

class MarkerCursorTest(unittest.TestCase):
    """P0-2: expectations only match markers emitted after the triggering step."""

    class FakeApp:
        def __init__(self, markers: list[runner.Marker], cursor: int) -> None:
            self.markers = markers
            self.step_cursor = cursor

        def find(self, event, fields=None, since=None):
            start = self.step_cursor if since is None else since
            return [
                m for m in self.markers[start:]
                if m.event == event
                and (not fields or all(m.fields.get(k) == v for k, v in fields.items()))
            ]

        def poll(self) -> None:
            pass

    def test_old_marker_does_not_satisfy_a_new_step(self) -> None:
        old = runner.Marker("action", {"name": "navigate"}, 1.0, "old")
        app = self.FakeApp([old], cursor=1)
        with self.assertRaises(runner.CaseFailure):
            runner.Runner._expect(None, app, {"event": "action", "fields": {"name": "navigate"}}, False)

    def test_old_marker_does_not_fail_expect_absent(self) -> None:
        old = runner.Marker("action", {"name": "navigate"}, 1.0, "old")
        app = self.FakeApp([old], cursor=1)
        detail = runner.Runner._expect(None, app, {"event": "action", "fields": {"name": "navigate"}}, True)
        self.assertIn("no action", detail)

    def test_fresh_marker_satisfies_expectation(self) -> None:
        old = runner.Marker("action", {"name": "old"}, 1.0, "old")
        fresh = runner.Marker("action", {"name": "navigate"}, 2.0, "fresh")
        app = self.FakeApp([old, fresh], cursor=1)
        detail = runner.Runner._expect(None, app, {"event": "action", "fields": {"name": "navigate"}}, False)
        self.assertIn("fresh", detail)


if __name__ == "__main__":
    unittest.main()
