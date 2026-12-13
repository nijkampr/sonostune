#!/usr/bin/env python3
"""Checks for the frame logic in android-ui.py. Run: python3 -I scripts/android-ui-test.py"""
import importlib.util
import os
import unittest

here = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("android_ui", os.path.join(here, "android-ui.py"))
ui = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ui)

UPRIGHT = {"the status bar": [(0, 0, 1080, 128)], "the navigation bar": [(0, 2337, 1080, 2400)]}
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


class OtherOrientation(unittest.TestCase):
    def test_fresh_frames_are_not_old(self):
        self.assertEqual(ui.other_orientation(UPRIGHT, 1080, 2400, "portrait"), [])
        self.assertEqual(ui.other_orientation(SIDEWAYS, 2400, 1080, "landscape"), [])

    def test_upright_frames_on_a_sideways_screen(self):
        old = ui.other_orientation(UPRIGHT, 2400, 1080, "landscape")
        self.assertEqual(old, [("the navigation bar", (0, 2337, 1080, 2400))])

    def test_sideways_frames_on_an_upright_screen(self):
        old = ui.other_orientation(SIDEWAYS, 1080, 2400, "portrait")
        self.assertEqual(len(old), 2)

    def test_mixed_frames_are_old(self):
        mixed = {"the status bar": [(0, 0, 1080, 128), (0, 0, 2400, 63)], "the navigation bar": [(0, 1017, 2400, 1080)]}
        self.assertTrue(ui.other_orientation(mixed, 2400, 1080, "landscape") == [])  # nothing taller than the screen
        mixed["the navigation bar"].append((0, 2337, 1080, 2400))
        self.assertEqual(len(ui.other_orientation(mixed, 2400, 1080, "landscape")), 1)

    def test_the_long_side_is_no_sign(self):
        # API 34 turned the other way: the tree is 2272 wide, the bars' frames are 2400 wide
        wide = {"the navigation bar": [(0, 1017, 2400, 1080)]}
        self.assertEqual(ui.other_orientation(wide, 2272, 1080, "landscape"), [])


if __name__ == "__main__":
    unittest.main()
