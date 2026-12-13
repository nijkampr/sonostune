#!/usr/bin/env python3
"""Checks for the frame logic in android-ui.py. Run: python3 -I scripts/android-ui-test.py (the android-e2e workflow runs it first)"""
import contextlib
import importlib.util
import io
import os
import tempfile
import unittest

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("android_ui", os.path.join(here, "android-ui.py"))
ui = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ui)

SIDEWAYS = {"the status bar": [(0, 0, 2400, 63)], "the navigation bar": [(0, 1017, 2400, 1080)]}


ANR = """WINDOW MANAGER LAST ANR (dumpsys window lastanr)
  Reason: Input dispatching timed out
    InsetsSource id=1 type=navigationBars frame=[0,2337][1080,2400] visible=true
    InsetsSource id=2 type=statusBars frame=[0,0][1080,128] visible=true
Last ANR continued
WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)
    InsetsSource id=5 type=navigationBars frame=[0,2337][1080,2400] visible=true
WINDOW MANAGER SESSIONS (dumpsys window sessions)
WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)
    InsetsSource id=3 type=navigationBars frame=[0,1017][2400,1080] visible=true
    InsetsSource id=4 type=statusBars frame=[0,0][2400,63] visible=true
"""


class LastAnr(unittest.TestCase):
    def test_the_frames_kept_from_the_last_anr_are_left_out(self):
        self.assertEqual(ui.bars(ANR), SIDEWAYS)

    def test_a_dump_without_an_anr_is_read_whole(self):
        text = ANR.split("SESSIONS (dumpsys window sessions)\n")[1]
        self.assertEqual(ui.bars(text), SIDEWAYS)

    def test_the_words_alone_in_the_middle_of_a_dump_cut_nothing(self):
        text = "WINDOW MANAGER DISPLAY CONTENTS\n  frame=[0,0][1080,128] statusBars\nWINDOW MANAGER DISPLAY CONTENTS\n"
        self.assertEqual(ui.bars(text), {"the status bar": [(0, 0, 1080, 128)]})


def tree(controls):
    """A sideways window's tree: the whole screen, then named controls at the given places."""
    node = '<node text="%s" resource-id="" class="android.widget.Button" package="p" content-desc="" bounds="[%d,%d][%d,%d]"/>'
    inner = "".join(node % ((name,) + box) for name, box in controls)
    return ('<hierarchy rotation="1"><node text="" resource-id="" class="android.widget.FrameLayout" package="p" content-desc="" '
            'bounds="[0,0][2400,1080]">' + inner + "</node></hierarchy>")


FINE = [("one", (200, 300, 600, 360)), ("two", (200, 400, 600, 460)), ("three", (200, 500, 600, 560))]


def run_edges(controls, window):
    with tempfile.TemporaryDirectory() as d:
        paths = [os.path.join(d, "ui.xml"), os.path.join(d, "window.txt")]
        for path, text in zip(paths, [tree(controls), window]):
            with open(path, "w") as f:
                f.write(text)
        with contextlib.redirect_stdout(io.StringIO()):
            return ui.edges(paths[0], paths[1], "p", "landscape", 420)


class Edges(unittest.TestCase):
    def test_a_control_below_the_fresh_bars_is_fine_next_to_the_frames_of_the_last_anr(self):
        # 90 to 120 is under the upright status bar of the ANR copy (0 to 128) but below the sideways one (0 to 63)
        self.assertEqual(run_edges(FINE + [("title", (200, 90, 600, 120))], ANR), 0)

    def test_a_control_under_the_fresh_status_bar_fails(self):
        self.assertEqual(run_edges(FINE + [("title", (200, 20, 600, 50))], ANR), 1)

    def test_the_frames_of_the_last_anr_count_when_the_dump_has_no_live_part_to_cut_to(self):
        self.assertEqual(run_edges(FINE + [("title", (200, 90, 600, 120))], ANR.split("DISPLAY CONTENTS", 1)[0]), 1)


if __name__ == "__main__":
    unittest.main()
