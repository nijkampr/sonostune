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


SHOWING = """    mIsImeShowing=true
    mImeHeight=820
        InsetsSource id=3 type=ime frame=[0,1517][1080,2400] visibleFrame=[0,1517][1080,2400] visible=true flags= insetsRoundedCornerFrame=false
        InsetsSourceControl: {3 mType=ime mSurfacePosition=Point(0, 128) mInsetsHint=Insets{left=0, top=0, right=0, bottom=883}}
      ImeInsetsSourceProvider
        mSource=InsetsSource id=3 type=ime frame=[0,1517][1080,2400] visibleFrame=[0,1517][1080,2400] visible=true flags= insetsRoundedCornerFrame=false
  Window #8 Window{c6d06d2 u0 InputMethod}:
    mFrame=[0,0][1080,2400] frame=[0,0][1080,2400]
"""
HIDDEN = """    mIsImeShowing=false
    mImeHeight=0
        InsetsSource id=3 type=ime frame=[0,0][0,0] visible=false flags= insetsRoundedCornerFrame=false
"""
# Android 16 spells the flags after the frame differently
SHOWING36 = "        InsetsSource id=3 type=ime frame=[0,1517][1080,2400] visibleFrame=[0,1517][1080,2400] visible=true flags= sideHint=BOTTOM boundingRects=null\n"
OLD = "        InsetsSource type=ITYPE_IME frame=[0,1517][1080,2400] visible=true\n"
LIVE = "WINDOW MANAGER DISPLAY CONTENTS (dumpsys window displays)\n"
ANR_HEAD = "WINDOW MANAGER LAST ANR (dumpsys window lastanr)\n"


class ImeFrames(unittest.TestCase):
    def test_the_keyboard_frame_is_read_from_the_ime_insets_of_api_34(self):
        self.assertEqual(ui.ime_frames(SHOWING), [(0, 1517, 1080, 2400)])

    def test_the_keyboard_frame_is_read_from_the_ime_insets_of_api_36(self):
        self.assertEqual(ui.ime_frames(SHOWING36), [(0, 1517, 1080, 2400)])

    def test_the_older_spelling_is_still_read(self):
        self.assertEqual(ui.ime_frames(OLD), [(0, 1517, 1080, 2400)])

    def test_the_input_method_windows_own_frame_is_not_the_keyboard(self):
        # it covers the whole screen; only the insets say what part is drawn
        self.assertEqual(ui.ime_frames("  Window #8 Window{c6 u0 InputMethod}:\n    mFrame=[0,0][1080,2400] frame=[0,0][1080,2400]\n"), [])

    def test_a_line_that_names_the_input_method_window_with_its_whole_screen_frame_is_not_the_keyboard(self):
        # this line passes the visible=true check, so only the pattern keeps it out (it once matched InputMethod and imeInsets)
        line = "  Window #8 Window{c6d06d2 u0 InputMethod}: frame=[0,0][1080,2400] visible=true\n"
        self.assertEqual(ui.ime_frames(line), [])
        self.assertEqual(ui.ime_frames(SHOWING + line), [(0, 1517, 1080, 2400)])

    def test_a_keyboard_that_is_not_visible_gives_no_frame(self):
        self.assertEqual(ui.ime_frames("        InsetsSource id=3 type=ime frame=[0,1517][1080,2400] visible=false flags=\n"), [])
        self.assertEqual(ui.ime_frames(HIDDEN), [])

    def test_the_visible_part_is_used_when_it_is_smaller_than_the_frame(self):
        line = "        InsetsSource id=3 type=ime frame=[0,1000][1080,2400] visibleFrame=[0,1517][1080,2400] visible=true flags=\n"
        self.assertEqual(ui.ime_frames(line), [(0, 1517, 1080, 2400)])

    def test_the_control_lines_with_a_type_but_no_frame_are_ignored(self):
        self.assertEqual(ui.ime_frames("        InsetsSourceControl: {3 mType=ime mSurfacePosition=Point(0, 128)}\n"), [])

    def test_the_frame_of_the_last_anr_is_left_out(self):
        # the copy from the ANR had a keyboard up; the live state has none
        anr = ANR_HEAD + OLD + LIVE + HIDDEN
        self.assertEqual(ui.ime_frames(anr), [])
        self.assertEqual(ui.ime_frames(ANR_HEAD + HIDDEN + LIVE + SHOWING), [(0, 1517, 1080, 2400)])

    def test_the_keyboard_is_shown_by_the_flag_of_the_live_part_only(self):
        self.assertTrue(ui.ime_showing(SHOWING))
        self.assertFalse(ui.ime_showing(HIDDEN))
        self.assertFalse(ui.ime_showing(ANR_HEAD + "    mIsImeShowing=true\n" + LIVE + HIDDEN))


def tree_with_box(box):
    return ('<hierarchy rotation="0"><node text="" class="android.widget.FrameLayout" package="p" bounds="[0,0][1080,2400]">'
            '<node text="" class="android.widget.EditText" package="p" bounds="[%d,%d][%d,%d]"/></node></hierarchy>' % box)


def run_above_ime(box, window):
    with tempfile.TemporaryDirectory() as d:
        paths = [os.path.join(d, "ui.xml"), os.path.join(d, "window.txt")]
        for path, text in zip(paths, [tree_with_box(box), window]):
            with open(path, "w") as f:
                f.write(text)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            return ui.above_ime(paths[0], paths[1], "p"), out.getvalue()


class AboveIme(unittest.TestCase):
    def test_a_box_above_the_keyboard_passes(self):
        self.assertEqual(run_above_ime((57, 856, 786, 982), SHOWING)[0], 0)

    def test_a_box_under_the_keyboard_fails(self):
        self.assertEqual(run_above_ime((57, 1600, 786, 1700), SHOWING)[0], 1)

    def test_a_box_that_touches_the_keyboard_edge_passes_and_one_pixel_into_it_fails(self):
        self.assertEqual(run_above_ime((57, 1400, 786, 1517), SHOWING)[0], 0)
        self.assertEqual(run_above_ime((57, 1400, 786, 1518), SHOWING)[0], 1)

    def test_a_keyboard_reported_as_shown_without_a_frame_fails(self):
        code, out = run_above_ime((57, 856, 786, 982), "    mIsImeShowing=true\n    mImeHeight=820\n")
        self.assertEqual(code, 1)
        self.assertIn("no frame", out)

    def test_no_keyboard_at_all_is_not_ready_so_the_script_asks_again(self):
        self.assertEqual(run_above_ime((57, 856, 786, 982), HIDDEN)[0], 2)

    def test_the_whole_window_of_the_input_method_gives_no_false_failure(self):
        window = SHOWING.replace("type=ime", "type=other")  # leaves only the window's own frame, which covers the screen
        self.assertEqual(run_above_ime((57, 856, 786, 982), window)[0], 1)  # shown, no frame: fails for that, not for the overlap
        self.assertNotIn("lies under", run_above_ime((57, 856, 786, 982), window)[1])


if __name__ == "__main__":
    unittest.main()
