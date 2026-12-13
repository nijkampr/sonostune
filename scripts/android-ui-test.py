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
