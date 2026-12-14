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


def room_tree(controls):
    """A phone upright, 1080x2400. Each control: (name, (left, top, right, bottom), pressable, selected)."""
    node = '<node text="%s" resource-id="" class="android.widget.TextView" package="p" content-desc="" clickable="%s" selected="%s" bounds="[%d,%d][%d,%d]"/>'
    inner = "".join(node % ((name, str(press).lower(), str(sel).lower()) + box) for name, box, press, sel in controls)
    return ('<hierarchy rotation="0"><node text="" resource-id="" class="android.widget.FrameLayout" package="p" content-desc="" '
            'bounds="[0,0][1080,2400]">' + inner + "</node></hierarchy>")


def bar(selected, top=2190):
    """The bar: four places, each 270 wide and 147 tall (56 dp at 2.625), above the gesture bar."""
    return [(name.capitalize(), (i * 270, top, (i + 1) * 270, top + 147), True, name == selected) for i, name in enumerate(ui.BAR)]


MINI = [("open the player", (0, 2043, 900, 2190), True, False), ("Pause", (900, 2043, 1080, 2190), True, False)]
HEAD = (40, 150, 600, 230)


def run_ui(command, controls, *args):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "ui.xml")
        with open(path, "w") as f:
            f.write(room_tree(controls))
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = command(path, "p", *args)
        return code, out.getvalue().strip()


class Screens(unittest.TestCase):
    """The screen is known by its heading, not by a word that also stands in the bar."""

    def test_sound_in_the_bar_and_in_the_heading_is_the_sound_screen_only_by_its_heading(self):
        page = [("Sound", HEAD, False, False), ("Bass", (40, 400, 1040, 520), False, False)]
        self.assertEqual(run_ui(ui.which_screen, page + bar("sound") + MINI), (0, "sound"))
        # the bar alone says Sound too, and says nothing of which screen is up: the heading is what counts
        self.assertEqual(run_ui(ui.which_screen, bar("sound")), (1, ""))

    def test_the_selected_place_alone_tells_playing_apart(self):
        room = [("Evening Drive", HEAD, True, False), ("Lantern", (40, 400, 1040, 520), False, False)]
        self.assertEqual(run_ui(ui.which_screen, room + bar("playing")), (0, "playing"))
        # a bar with another place selected and no heading is not Playing
        self.assertEqual(run_ui(ui.which_screen, room + bar("sound")), (1, ""))

    def test_a_button_with_the_name_of_a_page_does_not_make_it_that_page(self):
        # Playing has a button called queue: it is pressable, the queue's heading is not
        room = [("Evening Drive", HEAD, True, False), ("queue", (40, 1500, 1040, 1620), True, False)]
        self.assertEqual(run_ui(ui.which_screen, room + bar("playing")), (0, "playing"))

    def test_the_queue_has_its_own_heading_though_Playing_is_selected(self):
        page = [("queue", HEAD, False, False)]
        self.assertEqual(run_ui(ui.which_screen, page + bar("playing") + MINI), (0, "queue"))

    def test_a_row_of_more_that_has_the_name_of_a_page_is_not_that_page(self):
        # the row is pressable, the heading of the page is not
        more = [("more", HEAD, False, False), ("alarms", (40, 400, 1040, 540), True, False), ("rooms", (40, 540, 1040, 680), True, False)]
        self.assertEqual(run_ui(ui.which_screen, more + bar("more") + MINI), (0, "more"))
        alarms = [("alarms", HEAD, False, False)]
        self.assertEqual(run_ui(ui.which_screen, alarms + bar("more") + MINI), (0, "alarms"))

    def test_a_heading_in_the_fixed_area_does_not_count(self):
        # the song in the small player is called Sound, say: it is under the fixed area's top
        song = [("Sound", (200, 2060, 800, 2120), False, False)]
        self.assertEqual(run_ui(ui.which_screen, song + bar("playing") + MINI), (0, "playing"))

    def test_without_a_bar_no_screen_is_known(self):
        # the address screen, the list of rooms and a running measurement have no bar
        self.assertEqual(run_ui(ui.which_screen, [("Sound", HEAD, False, False), ("connect", (40, 900, 600, 1000), True, False)]), (1, ""))
        # four pressable words that are not in one row are no bar
        scattered = [(n.capitalize(), (0, 300 * i, 200, 300 * i + 100), True, False) for i, n in enumerate(ui.BAR)]
        self.assertEqual(run_ui(ui.which_screen, scattered), (1, ""))


class FixedArea(unittest.TestCase):
    def test_the_fixed_area_starts_at_the_small_player_or_at_the_bar(self):
        self.assertEqual(run_ui(ui.fixed_top_of, bar("playing")), (0, "2190"))
        self.assertEqual(run_ui(ui.fixed_top_of, bar("sound") + MINI), (0, "2043"))
        self.assertEqual(run_ui(ui.fixed_top_of, [("connect", (40, 900, 600, 1000), True, False)]), (0, "0"))

    def test_find_skips_the_bar_and_the_small_player(self):
        page = [("Sound", HEAD, False, False)]
        self.assertEqual(run_ui(ui.find, bar("sound") + MINI + page, ["sound"]), (0, "320 190"))
        # the bar's own place is found by the bar command
        self.assertEqual(run_ui(ui.bar_place, page + bar("playing"), "Sound"), (0, "405 2263"))
        self.assertEqual(run_ui(ui.bar_place, page, "Sound"), (1, ""))
        # only a control that is in the fixed area has nothing on the page to find
        self.assertEqual(run_ui(ui.find, bar("sound"), ["sound"])[0], 1)

    def test_the_small_players_open_button_is_found_by_its_own_command(self):
        self.assertEqual(run_ui(ui.mini_place, bar("sound") + MINI), (0, "450 2116"))
        self.assertEqual(run_ui(ui.mini_place, bar("sound")), (1, ""))

    def test_a_control_scrolled_under_the_small_player_is_down_and_never_tapped(self):
        # 2100 is about 87% of the height: the old rule would have tapped it, on the small player's pause button
        under = [("30 min", (40, 2060, 1040, 2180), True, False)]
        self.assertEqual(run_ui(ui.place, under + bar("sleep") + MINI, 2400, ["30 min"]), (3, "down"))
        above = [("30 min", (40, 1900, 1040, 2020), True, False)]
        self.assertEqual(run_ui(ui.place, above + bar("sleep") + MINI, 2400, ["30 min"]), (0, "540 1960"))
        # without a small player the page reaches down to the bar
        self.assertEqual(run_ui(ui.place, under + bar("sleep"), 2400, ["30 min"]), (0, "540 2120"))

    def test_place_takes_the_pages_control_and_not_the_bars_of_the_same_name(self):
        row = [("sound", (40, 700, 1040, 840), True, False)]
        self.assertEqual(run_ui(ui.place, bar("more") + row, 2400, ["sound"]), (0, "540 770"))
        self.assertEqual(run_ui(ui.place, bar("more"), 2400, ["sound"]), (1, ""))


if __name__ == "__main__":
    unittest.main()
