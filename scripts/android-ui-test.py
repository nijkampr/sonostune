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


def clipped_tree(clip, inside, outside, kind="ListView"):
    """A sideways window with a page that clips (a ListView in the tree) at `clip`: the controls of the page are in it; the others beside it."""
    node = '<node text="%s" resource-id="" class="android.widget.Button" package="p" content-desc="" bounds="[%d,%d][%d,%d]"/>'
    page = ('<node text="" resource-id="" class="android.widget.%s" package="p" content-desc="" bounds="[%d,%d][%d,%d]">' % ((kind,) + clip)
            + "".join(node % ((name,) + box) for name, box in inside) + "</node>")
    return ('<hierarchy rotation="1"><node text="" resource-id="" class="android.widget.FrameLayout" package="p" content-desc="" '
            'bounds="[0,0][2400,1080]">' + "".join(node % ((name,) + box) for name, box in outside) + page + "</node></hierarchy>")


def run_clipped(clip, inside, outside, *args, kind="ListView"):
    with tempfile.TemporaryDirectory() as d:
        paths = [os.path.join(d, "ui.xml"), os.path.join(d, "window.txt")]
        for path, text in zip(paths, [clipped_tree(clip, inside, outside, kind), ANR]):
            with open(path, "w") as f:
                f.write(text)
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = ui.edges(paths[0], paths[1], "p", "landscape", 420, *args)
        return code, out.getvalue()


PAGE = (183, 110, 2217, 970)
ON_PAGE = [("one", (200, 300, 600, 360)), ("two", (200, 400, 600, 460)), ("pause", (200, 500, 600, 560))]
PAST_THE_EDGE = ("Volume up", (2194, 971, 2278, 1055))


class ClippingPage(unittest.TestCase):
    def test_the_control_the_tree_lists_past_the_edge_of_the_page_is_not_drawn_there(self):
        self.assertEqual(run_clipped(PAGE, ON_PAGE + [PAST_THE_EDGE], [])[0], 0)

    def test_a_control_in_the_page_under_the_bar_still_fails(self):
        # the same place, but the page's own edge is under the bar: it is drawn there
        self.assertEqual(run_clipped((183, 110, 2217, 1060), ON_PAGE + [PAST_THE_EDGE], [])[0], 1)

    def test_a_control_outside_the_page_is_checked_like_any_other(self):
        # the bar of the window stands beside the page, not in it
        self.assertEqual(run_clipped(PAGE, ON_PAGE, [("more", (2000, 1000, 2300, 1060))])[0], 1)

    def test_only_a_clipping_view_cuts_what_is_in_it_a_plain_one_does_not(self):
        # the same control past the page's edge, under the navigation bar: in a plain view it is drawn there, so it fails
        # (a control of the window beside the page comes first, as the bar's places do: the drawing area is the window, not the page)
        bar = [("more", (1800, 900, 2000, 960))]
        self.assertEqual(run_clipped(PAGE, ON_PAGE + [PAST_THE_EDGE], bar)[0], 0)
        self.assertEqual(run_clipped(PAGE, ON_PAGE + [PAST_THE_EDGE], bar, kind="View")[0], 1)
        self.assertEqual(run_clipped(PAGE, ON_PAGE + [PAST_THE_EDGE], bar, kind="FrameLayout")[0], 1)

    def test_a_page_with_too_few_controls_is_not_ready(self):
        self.assertEqual(run_clipped(PAGE, ON_PAGE, [], (), 8)[0], 2)

    def test_a_page_without_a_known_control_is_not_ready(self):
        # still reading the speaker: a few controls, none of them the page's own
        code, out = run_clipped(PAGE, [("one", (200, 300, 600, 360)), ("two", (200, 400, 600, 460)), ("READING THE SPEAKER", (200, 500, 600, 560))], [], ("pause", "play"), 3)
        self.assertEqual(code, 2)
        self.assertIn("pause", out)

    def test_a_page_with_a_known_control_and_enough_controls_is_checked(self):
        self.assertEqual(run_clipped(PAGE, ON_PAGE, [], ("PAUSE", "play"), 3)[0], 0)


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


def paged_tree(clip, inside, below):
    """A window with a page that clips (a ListView in the tree) at `clip`; `inside`: (name, bounds) buttons in it; `below`: what stands under
    the page, as in room_tree. Made up, for a screen 2400 high."""
    node = '<node text="" class="android.%s" package="p" content-desc="%s" bounds="[%d,%d][%d,%d]"/>'
    fixed = "".join(node % ((KINDS[kind].removeprefix("android."), name) + box) for name, box, kind, _ in below)
    page = ('<node text="" class="android.widget.ListView" package="p" content-desc="" bounds="[%d,%d][%d,%d]">' % clip
            + "".join(node % (("widget.Button", name) + box) for name, box in inside) + "</node>")
    return '<hierarchy rotation="0"><node text="" class="android.widget.FrameLayout" package="p" bounds="[0,0][1080,2400]">' + fixed + page + "</node></hierarchy>"


def place_on_page(clip, inside, word, below=None):
    """`below` is the bar of four places unless it is given."""
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "ui.xml")
        with open(path, "w") as f:
            f.write(paged_tree(clip, inside, bar("playing") if below is None else below))
        return run_file(ui.place, path, "p", 2400, [word])


class TopOfThePage(unittest.TestCase):
    """Whether a control is under the top of the page is read from the page's own top edge, not from a share of the screen's height: with
    the emulator's 63 px status bar (not 126) the page starts at 110 and its first control has its middle at 173, above 8% of 2400."""

    def test_a_control_at_the_top_of_a_page_that_starts_under_a_short_status_bar_is_tapped(self):
        self.assertEqual(place_on_page((57, 110, 1022, 2142), [("queue", (896, 110, 1022, 236))], "queue"), (0, "959 173"))

    def test_the_same_with_the_tall_status_bar(self):
        self.assertEqual(place_on_page((57, 173, 1022, 2142), [("queue", (896, 173, 1022, 299))], "queue"), (0, "959 236"))

    def test_a_control_scrolled_above_the_edge_of_the_page_is_up(self):
        self.assertEqual(place_on_page((57, 110, 1022, 2142), [("queue", (896, 20, 1022, 146))], "queue"), (3, "up"))

    def test_under_a_heading_that_stays_in_place_the_edge_of_the_page_decides(self):
        # the heading (Sound, Queue) is above the page, which starts at 304: a control whose middle is above that is hidden, one below it is shown
        clip = (57, 304, 1022, 1995)
        self.assertEqual(place_on_page(clip, [("undo", (896, 178, 1022, 304))], "undo"), (3, "up"))
        self.assertEqual(place_on_page(clip, [("undo", (896, 250, 1022, 356))], "undo"), (3, "up"))
        self.assertEqual(place_on_page(clip, [("undo", (896, 251, 1022, 357))], "undo"), (0, "959 304"))

    def test_a_control_past_the_bottom_edge_of_the_page_is_down(self):
        self.assertEqual(place_on_page((57, 110, 1022, 2142), [("queue", (896, 2142, 1022, 2268))], "queue"), (3, "down"))

    def test_a_control_under_the_small_player_is_down_also_when_the_page_goes_on_behind_it(self):
        clip = (57, 110, 1022, 2190)
        button = [("queue", (896, 2050, 1022, 2176))]
        self.assertEqual(place_on_page(clip, button, "queue", bar("playing") + MINI), (3, "down"))
        self.assertEqual(place_on_page(clip, button, "queue"), (0, "959 2113"))

    def test_without_a_bar_a_control_at_the_bottom_of_the_screen_is_down_also_on_a_page_that_clips(self):
        self.assertEqual(place_on_page((57, 110, 1022, 2400), [("next", (57, 2250, 1022, 2376))], "next", []), (3, "down"))
        self.assertEqual(place_on_page((57, 110, 1022, 2400), [("next", (57, 2100, 1022, 2226))], "next", []), (0, "539 2163"))

    def test_without_a_page_that_clips_the_share_of_the_height_is_the_fallback(self):
        self.assertEqual(run_ui(ui.place, [("title", (40, 100, 1040, 200), "button", False)], 2400, ["title"]), (3, "up"))
        self.assertEqual(run_ui(ui.place, [("title", (40, 300, 1040, 400), "button", False)], 2400, ["title"]), (0, "540 350"))


def menu_tree(clip, box, items):
    """A page that clips (a ListView) with a text box in it whose menu hangs under the box in the tree, as the app's tree has it (a made-up
    copy of the dump of the failed run): the page's own control "save" under the box, and `items` (name, bounds) in the menu."""
    node = '<node text="" class="android.widget.%s" package="p" content-desc="%s" bounds="[%d,%d][%d,%d]"%s'
    menu = "".join(node % (("Button", name) + b + ("/>",)) for name, b in items)
    field = (node % (("EditText", "") + box + (">",))
             + node % (("View", "") + (0, 0, 0, 0) + (">",)) + menu + "</node></node>")
    page = node % (("ListView", "") + clip + (">",)) + field + node % (("Button", "save", 57, 1330, 372, 1456, "/>")) + "</node>"
    return '<hierarchy rotation="0"><node text="" class="android.widget.FrameLayout" package="p" bounds="[0,0][1080,2400]">' + page + "</node></hierarchy>"


def find_in_menu_tree(clip, box, items, word):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "ui.xml")
        with open(path, "w") as f:
            f.write(menu_tree(clip, box, items))
        return run_file(ui.find, path, "p", [word])


class MenuOverTheEdgeOfThePage(unittest.TestCase):
    """The menu of a text box is drawn over the page, not in it: a long press on a box that sits low (the page's end is above the keyboard)
    opens a menu whose last item has its middle on or past the page's bottom edge, and it is there (the failed API 36 runs of 25 Dec)."""

    CLIP = (57, 304, 1022, 1469)
    BOX = (57, 1178, 1022, 1304)
    MENU = [("Paste", (557, 1259, 977, 1385)), ("Select all", (557, 1406, 977, 1532))]

    def test_a_menu_item_with_its_middle_past_the_edge_of_the_page_is_found_and_tapped(self):
        self.assertEqual(find_in_menu_tree(self.CLIP, self.BOX, self.MENU, "Select all"), (0, "767 1469"))
        self.assertEqual(find_in_menu_tree(self.CLIP, self.BOX, self.MENU, "Paste"), (0, "767 1322"))

    def test_a_control_of_the_page_itself_past_the_edge_is_still_not_there(self):
        # the same tree: "save" in the page, with its middle below the edge
        self.assertEqual(find_in_menu_tree((57, 304, 1022, 1380), self.BOX, self.MENU, "save")[0], 1)

    def test_a_menu_that_did_not_open_is_not_found(self):
        self.assertEqual(find_in_menu_tree(self.CLIP, self.BOX, [], "Select all")[0], 1)
        self.assertEqual(find_in_menu_tree(self.CLIP, self.BOX, self.MENU, "Cut")[0], 1)

    def test_a_menu_item_with_no_place_is_not_tapped(self):
        self.assertEqual(find_in_menu_tree(self.CLIP, self.BOX, [("Select all", (0, 0, 0, 0))], "Select all")[0], 1)


# What the emulator's tree looks like (a real dump, shortened, with the made-up data of the fake speaker): clickable="false" on every node,
# buttons are class android.widget.Button, the places of the bar and the headings are class android.view.View with a name, and the place
# that is open has selected="true". Nodes that are out of the view have the bounds [0,0][0,0].
REAL = """<?xml version='1.0' encoding='UTF-8' standalone='yes' ?><hierarchy rotation="0"><node text="" class="android.widget.FrameLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]">
    <node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="playing" clickable="false" selected="true" bounds="[0,2189][270,2336]" />
    <node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="sound" clickable="false" selected="false" bounds="[270,2189][540,2336]" />
    <node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="sleep" clickable="false" selected="false" bounds="[540,2189][810,2336]" />
    <node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="more" clickable="false" selected="false" bounds="[810,2189][1080,2336]" />
    <node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="Fake Room" clickable="false" selected="false" bounds="[57,173][1022,299]" />
    <node text="Tom &amp; Jerry" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="Tom &amp; Jerry" clickable="false" selected="false" bounds="[281,359][507,407]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="PREVIOUS" clickable="false" selected="false" bounds="[92,726][327,852]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="PAUSE" clickable="false" selected="false" bounds="[348,726][522,852]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="NEXT" clickable="false" selected="false" bounds="[543,726][696,852]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="Volume down" clickable="false" selected="false" bounds="[685,1203][811,1329]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="Volume up" clickable="false" selected="false" bounds="[832,1203][958,1329]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="VOLUME CEILING" clickable="false" selected="false" bounds="[57,1529][416,1655]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="UNDO" clickable="false" selected="false" bounds="[57,1707][1022,1833]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="queue" clickable="false" selected="false" bounds="[57,1896][1022,2022]" />
    <node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="PROFILES" clickable="false" selected="false" bounds="[57,2179][212,2217]" />
    <node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="Undo puts the sound back" clickable="false" selected="false" bounds="[597,2178][1022,2219]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="FILM" clickable="false" selected="false" bounds="[57,2303][211,2400]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="MUSIC" clickable="false" selected="false" bounds="[232,2303][405,2400]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="SAVE" clickable="false" selected="false" bounds="[0,0][0,0]" />
    <node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="FOR A WHILE" clickable="false" selected="false" bounds="[0,0][0,0]" />
    <node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="30 MIN" clickable="false" selected="false" bounds="[0,0][0,0]" />
</node></hierarchy>"""
PKG = "nl.itsrene.tune.debug"
KINDS = {"view": "android.view.View", "button": "android.widget.Button", "text": "android.widget.TextView", "edit": "android.widget.EditText"}


def room_tree(controls):
    """A phone upright, 1080x2400, as the emulator's tree is written: nothing is clickable. Each control: (name, (left, top, right, bottom),
    kind, selected) with the kind view, button or text."""
    node = '<node text="" class="%s" package="p" content-desc="%s" clickable="false" selected="%s" bounds="[%d,%d][%d,%d]" />'
    inner = "".join(node % ((KINDS[kind], name, str(sel).lower()) + box) for name, box, kind, sel in controls)
    return ('<hierarchy rotation="0"><node text="" resource-id="" class="android.widget.FrameLayout" package="p" content-desc="" '
            'bounds="[0,0][1080,2400]">' + inner + "</node></hierarchy>")


def bar(selected, top=2190):
    """The bar: four places, each 270 wide and 147 tall (56 dp at 2.625), above the gesture bar."""
    return [(name, (i * 270, top, (i + 1) * 270, top + 147), "view", name == selected) for i, name in enumerate(ui.BAR)]


MINI = [("open the player", (0, 2043, 900, 2190), "button", False), ("Pause", (900, 2043, 1080, 2190), "button", False)]
HEAD = (40, 150, 600, 230)


def run_ui(command, controls, *args):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "ui.xml")
        with open(path, "w") as f:
            f.write(room_tree(controls))
        return run_file(command, path, "p", *args)


def run_file(command, path, package, *args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = command(path, package, *args)
    return code, out.getvalue().strip()


def run_real(command, *args, xml=REAL):
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "ui.xml")
        with open(path, "w") as f:
            f.write(xml)
        return run_file(command, path, PKG, *args)


class RealDump(unittest.TestCase):
    """The tree the emulator really gave (Playing, on API 34), where every node says clickable=false."""

    def test_the_bar_is_found_by_its_names_and_its_row_not_by_a_click_listener(self):
        self.assertEqual(run_real(ui.fixed_top_of), (0, "2189"))
        self.assertEqual(run_real(ui.bar_place, "Sound"), (0, "405 2262"))
        self.assertEqual(run_real(ui.bar_place, "More"), (0, "945 2262"))

    def test_playing_is_known_by_its_selected_place_with_no_small_player(self):
        self.assertEqual(run_real(ui.which_screen), (0, "playing"))

    def test_a_button_of_the_page_is_found_by_its_name_and_its_middle(self):
        self.assertEqual(run_real(ui.find, ["pause"]), (0, "435 789"))
        self.assertEqual(run_real(ui.place, 2400, ["pause"]), (0, "435 789"))
        self.assertEqual(run_real(ui.place, 2400, ["queue"]), (0, "539 1959"))

    def test_what_is_under_the_bar_is_down_and_never_tapped(self):
        # PROFILES starts above the bar and its middle (2198) is under it; FILM lies under the bar and the gesture bar
        self.assertEqual(run_real(ui.place, 2400, ["profiles"]), (3, "down"))
        self.assertEqual(run_real(ui.place, 2400, ["film"]), (3, "down"))
        self.assertEqual(run_real(ui.find, ["film"]), (1, ""))
        self.assertEqual(run_real(ui.find, ["profiles"]), (1, ""))

    def test_what_is_out_of_the_view_has_empty_bounds_and_is_unknown(self):
        self.assertEqual(run_real(ui.place, 2400, ["save"]), (3, "unknown"))
        self.assertEqual(run_real(ui.find, ["save"]), (1, ""), "bounds that are not a place are not tapped")

    def test_the_room_name_is_a_view_with_a_name_and_not_one_of_the_pages_headings(self):
        # it is a view like the headings are, but its name is the room's: no screen is known by it, Playing is by the bar
        self.assertEqual(run_real(ui.which_screen), (0, "playing"))


class Screens(unittest.TestCase):
    """The screen is known by its heading, not by a word that also stands in the bar."""

    def test_sound_in_the_bar_and_in_the_heading_is_the_sound_screen_only_by_its_heading(self):
        page = [("Sound", HEAD, "view", False), ("Bass", (40, 400, 1040, 520), "button", False)]
        self.assertEqual(run_ui(ui.which_screen, page + bar("sound") + MINI), (0, "sound"))
        # the bar alone says Sound too, and says nothing of which screen is up: the heading is what counts
        self.assertEqual(run_ui(ui.which_screen, bar("sound")), (1, ""))

    def test_the_selected_place_alone_tells_playing_apart(self):
        room = [("Evening Drive", HEAD, "view", False), ("Lantern", (40, 400, 1040, 520), "text", False)]
        self.assertEqual(run_ui(ui.which_screen, room + bar("playing")), (0, "playing"))
        # a bar with another place selected and no heading is not Playing
        self.assertEqual(run_ui(ui.which_screen, room + bar("sound")), (1, ""))

    def test_a_button_with_the_name_of_a_page_does_not_make_it_that_page(self):
        # Playing has a button called queue: it is a button, the queue's heading is a view
        room = [("Evening Drive", HEAD, "view", False), ("queue", (40, 1500, 1040, 1620), "button", False)]
        self.assertEqual(run_ui(ui.which_screen, room + bar("playing")), (0, "playing"))

    def test_the_queue_has_its_own_heading_though_Playing_is_selected(self):
        page = [("queue", HEAD, "view", False)]
        self.assertEqual(run_ui(ui.which_screen, page + bar("playing") + MINI), (0, "queue"))

    def test_the_queue_without_its_heading_is_never_taken_for_playing(self):
        # the queue selects Playing in the bar too; it has the small player, and Playing has not. Not knowing is better than the wrong screen.
        rows = [("Track one", (40, 400, 1040, 520), "button", False)]
        self.assertEqual(run_ui(ui.which_screen, rows + bar("playing") + MINI), (1, ""))
        # and the same page with its heading, and Playing with no small player, are what they are
        self.assertEqual(run_ui(ui.which_screen, [("queue", HEAD, "view", False)] + rows + bar("playing") + MINI), (0, "queue"))
        self.assertEqual(run_ui(ui.which_screen, [("Evening Drive", HEAD, "view", False)] + bar("playing")), (0, "playing"))

    def test_a_small_player_with_no_bounds_is_not_one(self):
        # out of the view: the tree lists it with empty bounds
        gone = [("open the player", (0, 0, 0, 0), "button", False)]
        self.assertEqual(run_ui(ui.which_screen, [("Evening Drive", HEAD, "view", False)] + bar("playing") + gone), (0, "playing"))

    def test_a_row_of_more_that_has_the_name_of_a_page_is_not_that_page(self):
        # the row is a button, the heading of the page is a view
        more = [("more", HEAD, "view", False), ("alarms", (40, 400, 1040, 540), "button", False), ("rooms", (40, 540, 1040, 680), "button", False)]
        self.assertEqual(run_ui(ui.which_screen, more + bar("more") + MINI), (0, "more"))
        alarms = [("alarms", HEAD, "view", False)]
        self.assertEqual(run_ui(ui.which_screen, alarms + bar("more") + MINI), (0, "alarms"))

    def test_the_pages_under_more_are_known_by_their_headings(self):
        for heading, screen in [("language", "language"), ("check my system", "check"), ("say something", "say"), ("backup", "backup"), ("measure the room", "measure"), ("seats", "seats"), ("blind test", "blind")]:
            self.assertEqual(run_ui(ui.which_screen, [(heading, HEAD, "view", False)] + bar("more") + MINI), (0, screen))

    def test_a_heading_in_the_fixed_area_does_not_count(self):
        # the song in the small player is called Sound, say: it is under the fixed area's top
        song = [("Sound", (200, 2060, 800, 2120), "view", False)]
        self.assertEqual(run_ui(ui.which_screen, song + bar("sound") + MINI), (1, ""))

    def test_without_a_bar_no_screen_is_known(self):
        # the address screen, the list of rooms and a running measurement have no bar
        self.assertEqual(run_ui(ui.which_screen, [("Sound", HEAD, "view", False), ("connect", (40, 900, 600, 1000), "button", False)]), (1, ""))
        # four views that are not in one row are no bar
        scattered = [(n, (0, 300 * i, 200, 300 * i + 100), "view", False) for i, n in enumerate(ui.BAR)]
        self.assertEqual(run_ui(ui.which_screen, scattered), (1, ""))


class FixedArea(unittest.TestCase):
    def test_the_fixed_area_starts_at_the_small_player_or_at_the_bar(self):
        self.assertEqual(run_ui(ui.fixed_top_of, bar("playing")), (0, "2190"))
        self.assertEqual(run_ui(ui.fixed_top_of, bar("sound") + MINI), (0, "2043"))
        self.assertEqual(run_ui(ui.fixed_top_of, [("connect", (40, 900, 600, 1000), "button", False)]), (0, "0"))

    def test_find_skips_the_bar_and_the_small_player(self):
        page = [("Sound", HEAD, "view", False)]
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
        under = [("30 min", (40, 2060, 1040, 2180), "button", False)]
        self.assertEqual(run_ui(ui.place, under + bar("sleep") + MINI, 2400, ["30 min"]), (3, "down"))
        above = [("30 min", (40, 1900, 1040, 2020), "button", False)]
        self.assertEqual(run_ui(ui.place, above + bar("sleep") + MINI, 2400, ["30 min"]), (0, "540 1960"))
        # without a small player the page reaches down to the bar
        self.assertEqual(run_ui(ui.place, under + bar("sleep"), 2400, ["30 min"]), (0, "540 2120"))

    def test_place_takes_the_pages_control_and_not_the_bars_of_the_same_name(self):
        row = [("sound", (40, 700, 1040, 840), "button", False)]
        self.assertEqual(run_ui(ui.place, bar("more") + row, 2400, ["sound"]), (0, "540 770"))
        self.assertEqual(run_ui(ui.place, bar("more"), 2400, ["sound"]), (1, ""))


# real lines, as logcat -v threadtime prints them
JAVA = """12-14 10:15:01.700  4321  4321 E AndroidRuntime: FATAL EXCEPTION: main
12-14 10:15:01.700  4321  4321 E AndroidRuntime: Process: nl.itsrene.tune, PID: 4321
12-14 10:15:01.700  4321  4321 E AndroidRuntime: java.lang.IllegalStateException: no
"""
SIGNAL = """12-14 10:15:01.123  4321  4321 F libc    : Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault addr 0x0 in tid 4321 (tune), pid 4321 (nl.itsrene.tune)
12-14 10:15:01.456  4400  4400 F DEBUG   : Cmdline: nl.itsrene.tune
12-14 10:15:01.456  4400  4400 F DEBUG   : pid: 4321, tid: 4321, name: tune  >>> nl.itsrene.tune <<<
"""
ABORT = """12-14 10:20:00.001  5001  5001 F libc    : Fatal signal 6 (SIGABRT), code -1 (SI_QUEUE) in tid 5001 (tune), pid 5001 (nl.itsrene.tune)
12-14 10:20:00.050  5100  5100 F DEBUG   : pid: 5001, tid: 5001, name: tune  >>> nl.itsrene.tune <<<
12-14 10:20:00.051  5100  5100 F DEBUG   : Abort message: 'panic in a function that cannot unwind'
"""
CLOSED = """12-14 10:30:00.100  1000  1100 I ActivityManager: Process nl.itsrene.tune (pid 6001) has died: cch+5 CEM
12-14 10:30:00.101  1000  1100 W ActivityManager: Force removing ActivityRecord{1 u0 nl.itsrene.tune/.MainActivity t5}: app died, no saved state
12-14 10:30:00.200  6002  6002 I sonostune: microphone: asking
"""
OTHERS = """12-14 10:40:00.001  7001  7001 E AndroidRuntime: FATAL EXCEPTION: main
12-14 10:40:00.001  7001  7001 E AndroidRuntime: Process: com.example.other, PID: 7001
12-14 10:40:01.123  7001  7001 F libc    : Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault addr 0x0 in tid 7001 (other), pid 7001 (com.example.other)
12-14 10:40:01.456  7100  7100 F DEBUG   : pid: 7001, tid: 7001, name: other  >>> com.example.other <<<
12-14 10:40:02.000  7001  7001 E AndroidRuntime: Process: nl.itsrene.tune.test, PID: 7002
"""


SERVICE = """12-14 11:00:00.001  8001  8001 E AndroidRuntime: FATAL EXCEPTION: main
12-14 11:00:00.001  8001  8001 E AndroidRuntime: Process: nl.itsrene.tune:player, PID: 8001
"""
SERVICE_SIGNAL = """12-14 11:01:00.123  8002  8002 F libc    : Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault addr 0x0 in tid 8002 (player), pid 8002 (nl.itsrene.tune:player)
"""
SERVICE_HEADER = """12-14 11:01:00.456  8100  8100 F DEBUG   : pid: 8002, tid: 8002, name: player  >>> nl.itsrene.tune:player <<<
"""
NEIGHBOURS = """12-14 11:02:00.001  9001  9001 E AndroidRuntime: FATAL EXCEPTION: main
12-14 11:02:00.001  9001  9001 E AndroidRuntime: Process: nl.itsrene.tunes:player, PID: 9001
12-14 11:02:00.123  9002  9002 F libc    : Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR), fault addr 0x0 in tid 9002 (x), pid 9002 (nl.itsrene.tuner:player)
12-14 11:02:00.456  9100  9100 F DEBUG   : pid: 9002, tid: 9002, name: x  >>> nl.itsrene.tune.other:player <<<
"""


class Crashes(unittest.TestCase):
    def test_our_own_player_process_is_ours_in_all_three_forms(self):
        for log in (SERVICE, SERVICE_SIGNAL, SERVICE_HEADER):
            self.assertEqual(len(ui.crash_lines(log, "nl.itsrene.tune")), 1, log)

    def test_an_app_whose_name_only_starts_like_ours_is_not_ours_even_with_a_process_name(self):
        self.assertEqual(ui.crash_lines(NEIGHBOURS, "nl.itsrene.tune"), [])

    pkg = "nl.itsrene.tune"

    def test_a_java_exception_in_our_process_is_a_crash(self):
        self.assertEqual(len(ui.crash_lines(JAVA, self.pkg)), 1)

    def test_a_signal_in_the_rust_library_is_a_crash_by_its_line_and_by_the_crash_report(self):
        self.assertEqual(len(ui.crash_lines(SIGNAL, self.pkg)), 2)

    def test_an_abort_is_a_crash(self):
        self.assertEqual(len(ui.crash_lines(ABORT, self.pkg)), 2)

    def test_the_process_dying_when_the_window_is_closed_is_not_a_crash(self):
        self.assertEqual(ui.crash_lines(CLOSED, self.pkg), [])

    def test_another_apps_crash_and_a_longer_package_name_are_not_ours(self):
        self.assertEqual(ui.crash_lines(OTHERS, self.pkg), [])

    def test_a_crash_among_normal_lines_is_found_and_the_exit_code_says_so(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "logcat.txt")
            for log, want in [(CLOSED + OTHERS + ABORT + CLOSED, 1), (CLOSED + OTHERS, 0), ("", 0)]:
                with open(path, "w") as f:
                    f.write(log)
                code, said = run_file(ui.crashes, path, self.pkg)
                self.assertEqual(code, want, said)
                if want:
                    self.assertIn("Fatal signal 6", said)


class TextBox(unittest.TestCase):
    """The name box of Sound is found as a text box (its class), not by a name: a hint is often no name in the tree."""

    def test_a_box_in_view_is_tapped_by_its_class_whatever_it_is_named(self):
        page = [("Save this sound", (40, 1300, 600, 1400), "button", False), ("", (40, 1100, 1040, 1220), "edit", False)]
        self.assertEqual(run_ui(ui.place, page + bar("sound") + MINI, 2400, ["@edittext"]), (0, "540 1160"))

    def test_a_box_below_the_page_says_down_and_one_above_says_up(self):
        under = [("", (40, 2060, 1040, 2180), "edit", False)]
        self.assertEqual(run_ui(ui.place, under + bar("sound") + MINI, 2400, ["@edittext"]), (3, "down"))
        over = [("", (40, 100, 1040, 200), "edit", False)]
        self.assertEqual(run_ui(ui.place, over + bar("sound") + MINI, 2400, ["@edittext"]), (3, "up"))

    def test_a_box_out_of_the_view_with_empty_bounds_is_unknown_so_the_page_is_scrolled(self):
        gone = [("", (0, 0, 0, 0), "edit", False)]
        self.assertEqual(run_ui(ui.place, gone + bar("sound") + MINI, 2400, ["@edittext"]), (3, "unknown"))

    def test_no_box_at_all_is_not_found_and_a_name_is_not_taken_for_a_box(self):
        page = [("Name", (40, 1100, 1040, 1220), "button", False)]
        self.assertEqual(run_ui(ui.place, page + bar("sound") + MINI, 2400, ["@edittext"]), (1, ""))
        # a box is no match for a name it does not have
        box = [("", (40, 1100, 1040, 1220), "edit", False)]
        self.assertEqual(run_ui(ui.place, box + bar("sound") + MINI, 2400, ["quiet"]), (1, ""))

    def test_present_sees_a_control_that_is_out_of_view_and_not_one_that_is_gone(self):
        out = [("Remove Quiet", (0, 0, 0, 0), "text", False)]
        self.assertEqual(run_ui(ui.present, out + bar("sound"), ["remove quiet"])[0], 0)
        self.assertEqual(run_ui(ui.present, bar("sound"), ["remove quiet"])[0], 1)


# the top of Sound as the emulator wrote it (API 34, e2e run 49648743322): the page is a ListView, and the tree stops at the first control past its
# edge ("height lower"): the name box, far below, is not in the tree at all, not even with empty bounds
SOUND_TOP = '''<hierarchy rotation="0"><node text="" class="android.widget.FrameLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.widget.LinearLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.widget.FrameLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.widget.LinearLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.widget.FrameLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.widget.FrameLayout" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,2400]"><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][0,0]"><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][0,0]"><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="playing" clickable="false" selected="false" bounds="[0,2189][270,2336]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="sound" clickable="false" selected="true" bounds="[270,2189][540,2336]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="sleep" clickable="false" selected="false" bounds="[540,2189][810,2336]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="more" clickable="false" selected="false" bounds="[810,2189][1080,2336]" /></node><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][0,0]"><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="open the player" clickable="false" selected="false" bounds="[0,2042][933,2189]" /><node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="Tom &amp; Jerry" clickable="false" selected="false" bounds="[178,2053][389,2097]" /><node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="The Band - Cartoons" clickable="false" selected="false" bounds="[178,2097][489,2135]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="pause" clickable="false" selected="false" bounds="[933,2053][1059,2179]" /></node><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][0,0]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][0,0]"><node text="SOUND" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="sound" clickable="false" selected="false" bounds="[57,183][356,251]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="undo" clickable="false" selected="false" bounds="[896,178][1022,304]" /></node><node text="" class="android.widget.ListView" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[57,304][1022,1995]"><node text="PROFILES" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="PROFILES" clickable="false" selected="false" bounds="[57,435][212,473]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="film" clickable="false" selected="false" bounds="[57,559][283,685]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="music" clickable="false" selected="false" bounds="[304,559][529,685]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="late" clickable="false" selected="false" bounds="[550,559][775,685]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="party" clickable="false" selected="false" bounds="[796,559][1022,685]" /><node text="EQ" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="EQ" clickable="false" selected="false" bounds="[57,842][94,880]" /><node text="0 = FLAT" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="0 = FLAT" clickable="false" selected="false" bounds="[867,842][1022,880]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="sub lower" clickable="false" selected="false" bounds="[57,1021][183,1147]" /><node text="+4" class="android.widget.SeekBar" package="nl.itsrene.tune.debug" content-desc="sub" clickable="false" selected="false" bounds="[560,1021][686,1147]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="sub higher" clickable="false" selected="false" bounds="[896,1021][1022,1147]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="bass lower" clickable="false" selected="false" bounds="[57,1265][183,1391]" /><node text="+1" class="android.widget.SeekBar" package="nl.itsrene.tune.debug" content-desc="bass" clickable="false" selected="false" bounds="[508,1265][634,1391]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="bass higher" clickable="false" selected="false" bounds="[896,1265][1022,1391]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="treble lower" clickable="false" selected="false" bounds="[57,1509][183,1635]" /><node text="0" class="android.widget.SeekBar" package="nl.itsrene.tune.debug" content-desc="treble" clickable="false" selected="false" bounds="[477,1509][603,1635]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="treble higher" clickable="false" selected="false" bounds="[896,1509][1022,1635]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="surround lower" clickable="false" selected="false" bounds="[57,1753][183,1879]" /><node text="0" class="android.widget.SeekBar" package="nl.itsrene.tune.debug" content-desc="surround" clickable="false" selected="false" bounds="[477,1753][603,1879]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="surround higher" clickable="false" selected="false" bounds="[896,1753][1022,1879]" /><node text="" class="android.widget.Button" package="nl.itsrene.tune.debug" content-desc="height lower" clickable="false" selected="false" bounds="[57,1997][183,2123]" /><node text="" class="android.widget.TextView" package="nl.itsrene.tune.debug" content-desc="Sleep timer set: Fake Room stops in 30 min" clickable="false" selected="false" bounds="[0,0][0,0]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[996,304][1022,1995]" /></node></node></node></node></node></node></node><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,0][1080,128]" /><node text="" class="android.view.View" package="nl.itsrene.tune.debug" content-desc="" clickable="false" selected="false" bounds="[0,2337][1080,2400]" /></node></hierarchy>'''


def sound_with(extra=(), scrolled=0):
    """SOUND_TOP with more children in its page (each: class, name, bounds), and the first controls moved up by `scrolled` pixels."""
    import xml.etree.ElementTree as ET
    root = ET.fromstring(SOUND_TOP)
    page = next(n for n in root.iter("node") if n.get("class", "").endswith("ListView"))
    if scrolled:
        for n in page.iter("node"):
            r = ui.rect(n.get("bounds"))
            if n is not page and r and r != (0, 0, 0, 0):
                n.set("bounds", "[%d,%d][%d,%d]" % (r[0], r[1] - scrolled, r[2], r[3] - scrolled))
    for cls, name, bounds in extra:
        ET.SubElement(page, "node", {"text": "", "class": cls, "package": PKG, "content-desc": name, "clickable": "false", "selected": "false", "bounds": bounds})
    return ET.tostring(root, encoding="unicode")


class FarDownThePage(unittest.TestCase):
    """A control far down a long page is not in the tree until the page has been scrolled to it: absent is not the same as not there."""

    def test_the_name_box_is_absent_at_the_top_and_that_is_exit_1_so_the_caller_must_scroll_on(self):
        self.assertEqual(run_real(ui.place, 2400, ["@edittext"], xml=SOUND_TOP), (1, ""))
        self.assertEqual(run_real(ui.present, ["@edittext"], xml=SOUND_TOP)[0], 1)
        self.assertEqual(run_real(ui.present, ["remove quiet"], xml=SOUND_TOP)[0], 1)

    def test_the_first_control_past_the_pages_edge_is_down_and_not_found_as_in_view(self):
        # "height lower" lies at 1997..2123, below the page (which ends at 1995) and above the small player: it is not drawn
        self.assertEqual(run_real(ui.place, 2400, ["height lower"], xml=SOUND_TOP), (3, "down"))
        self.assertEqual(run_real(ui.find, ["height lower"], xml=SOUND_TOP)[0], 1)
        self.assertEqual(run_real(ui.find, ["sub higher"], xml=SOUND_TOP)[0], 0)

    def test_after_a_swipe_the_box_is_in_the_tree_and_is_tapped(self):
        xml = sound_with([("android.widget.EditText", "", "[57,1400][1022,1526]"), ("android.widget.Button", "save this sound", "[57,1560][400,1640]")], scrolled=600)
        self.assertEqual(run_real(ui.place, 2400, ["@edittext"], xml=xml), (0, "539 1463"))

    def test_the_list_of_own_profiles_is_proved_by_its_neighbours_in_view(self):
        # the box and the heading after the list are both in view, and there is no row of Quiet between them
        base = [("android.widget.EditText", "", "[57,800][1022,926]"), ("android.widget.Button", "save this sound", "[57,960][400,1040]"), ("android.widget.TextView", "FOR A WHILE", "[57,1100][400,1140]")]
        none = sound_with(base)
        self.assertEqual(run_real(ui.find, ["@edittext"], xml=none)[0], 0)
        self.assertEqual(run_real(ui.find, ["for a while"], xml=none)[0], 0)
        self.assertEqual(run_real(ui.present, ["remove quiet"], xml=none)[0], 1)
        # with the row, it is there (present sees it)
        withrow = sound_with(base + [("android.widget.Button", "Remove Quiet", "[57,1000][1022,1090]")])
        self.assertEqual(run_real(ui.present, ["remove quiet"], xml=withrow)[0], 0)
        # a heading that is past the page's edge is not in view, so the end of the list is not proved
        below = sound_with(base[:2] + [("android.widget.TextView", "FOR A WHILE", "[57,2000][400,2040]")])
        self.assertEqual(run_real(ui.find, ["for a while"], xml=below)[0], 1)


class NamedLike(unittest.TestCase):
    def test_a_name_matches_by_its_whole_words_or_by_a_star_prefix(self):
        self.assertTrue(ui.is_named("Remove", ["remove"]))
        self.assertTrue(ui.is_named("1  The Lantern Club - Evening Drive", ["1  *"]))
        self.assertFalse(ui.is_named("11  Another", ["1  *"]))
        self.assertFalse(ui.is_named("Remove Quiet", ["remove"]), "a longer name is not the word")
        self.assertFalse(ui.is_named("2  Song", ["1  *"]))


if __name__ == "__main__":
    unittest.main()
