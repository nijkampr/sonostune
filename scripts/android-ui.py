#!/usr/bin/env python3
"""Reads what the Android emulator test dumped: uiautomator's screen tree and the system's window dump.
Only the standard library; the emulator test runs it as `python3 -I scripts/android-ui.py ...`.

  find  <ui.xml> <package> <word>...   print "x y", the middle of the first control named by one of the words (on the page: not in
                                       the fixed area at the bottom, where the bar and the small player are)
  place <ui.xml> <package> <screen height> <word>...
                                       say where the first control named by one of the words is: "x y" when it can be tapped
                                       (its middle is on the page), "down" or "up" when it must be scrolled into view,
                                       "unknown" when the tree lists it with empty bounds [0,0][0,0] (off the page, but the
                                       tree does not say on which side). A control under the fixed area at the bottom is "down":
                                       it is hidden there until the page is scrolled
  state <ui.xml> <package> <word>...   print "on" or "off" for the first switch named by one of the words (its checked state in the
                                       tree: the screen reader's own answer), exit 1 when there is no such switch
  bar   <ui.xml> <package> <word>      print "x y", the middle of that place of the bar at the bottom (playing, sound, sleep or more)
  screen <ui.xml> <package>            print which screen is up (playing, sound, sleep, more, queue, rooms, favourites, alarms,
                                       automatic, measure, language, backup, check, say, seats or blind), known by its heading (a view named like the screen) and, for
                                       Playing, by the selected place of the bar with no small player; the same word in the bar does not count
  mini  <ui.xml> <package>             print "x y", the middle of the small player's open button (1 when there is no small player)
  fixed-top <ui.xml> <package>         print the y where the fixed area at the bottom starts (0 when there is none)
  text  <ui.xml> <package>             print the text of the first text box
  crashes <logcat.txt> <package>       print the lines where our app crashed (a Java exception, or a signal or abort in the Rust
                                       library) and exit 1; exit 0 when it did not. Another app's crash is not ours
  above-ime <ui.xml> <window.txt> <package>
                                       fail when the text box lies under the keyboard, or the keyboard is showing and has no frame;
                                       2 while no keyboard shows yet
  edges <ui.xml> <window.txt> <package> <portrait|landscape> [density [least [word]...]]
                                       fail when a control is drawn under the status bar or the navigation bar; 2 (not ready yet) while
                                       fewer than <least> named controls show or none is named by one of the words (the page is not
                                       filled in yet). What a clipping page lists past its edge is not counted as drawn

Exit codes: 0 found or fine, 1 not found or a real problem, 2 not ready yet (try again: no tree, or not turned yet),
3 (place only) the control is there but must be scrolled, so the word on stdout is down, up or unknown.
"""
import re
import sys
import xml.etree.ElementTree as ET

BOUNDS = re.compile(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]")
FRAME = re.compile(r"[Ff]rame=\[(\d+),(\d+)\]\[(\d+),(\d+)\]")
# the system names the same bars differently from one Android version to the next
BARS = {
    "the status bar": re.compile(r"statusBars|ITYPE_STATUS_BAR"),
    "the navigation bar": re.compile(r"navigationBars|ITYPE_NAVIGATION_BAR"),
}


def rect(text):
    m = BOUNDS.search(text or "")
    return tuple(int(g) for g in m.groups()) if m else None


def load(path):
    try:
        return ET.parse(path)
    except (ET.ParseError, OSError):
        return None


def nodes(path, package):
    tree = load(path)
    if tree is None:
        return None
    parents = {child: parent for parent in tree.iter() for child in parent}
    out = []
    for n in tree.iter("node"):
        if n.get("package") != package:
            continue
        attrib = dict(n.attrib)
        # the page that clips (a ListView with a size): what lies outside it is not drawn, though the tree lists the first control past its edge
        # (what hangs under a text box is its menu: that is drawn over the page, also past the page's edge, so the page does not clip it)
        up = parents.get(n)
        while up is not None:
            if "EditText" in up.get("class", ""):
                break
            c = rect(up.get("bounds"))
            if c and "ListView" in up.get("class", "") and c[2] > c[0] and c[3] > c[1]:
                attrib["_clip"] = ",".join(str(v) for v in c)
                break
            up = parents.get(up)
        out.append(attrib)
    return out


def placed(path, package):
    """Every control of the window as (attributes, rect). What lies in a clipping view (the page: a ScrollView, which the tree shows as a
    ListView) is cut to that view: the tree also lists the first control past its edge, so a screen reader can scroll to it, and that one
    is not drawn there. A control that lies wholly outside the view it is in has rect None."""
    tree = load(path)
    if tree is None:
        return None
    parents = {child: parent for parent in tree.iter() for child in parent}
    out = []
    for n in tree.iter("node"):
        if n.get("package") != package:
            continue
        r = rect(n.get("bounds"))
        up = parents.get(n)
        while r and up is not None:
            c = rect(up.get("bounds"))
            if c and "ListView" in up.get("class", "") and c[2] > c[0] and c[3] > c[1]:
                r = (max(r[0], c[0]), max(r[1], c[1]), min(r[2], c[2]), min(r[3], c[3]))
                if r[2] <= r[0] or r[3] <= r[1]:
                    r = None
            up = parents.get(up)
        out.append((n.attrib, r))
    return out


def drawing_area(path, package):
    """The place the window draws in: the first view with a size above the first control with a name."""
    tree = load(path)
    if tree is None:
        return None
    parents = {child: parent for parent in tree.iter() for child in parent}
    for n in tree.iter("node"):
        if n.get("package") == package and name_of(n.attrib):
            # the screen reader's own root view has no size of its own: the first ancestor that has one is the place
            up = parents.get(n)
            while up is not None:
                r = rect(up.get("bounds"))
                # (the page that clips is not the window: the bar of the window stands beside it)
                if r and r[2] > r[0] and r[3] > r[1] and "ListView" not in up.get("class", ""):
                    return r
                up = parents.get(up)
    return None


def name_of(n):
    return (n.get("text") or n.get("content-desc") or "").strip()


# The window of a room has a fixed area at the bottom: the bar (Playing, Sound, Sleep, More) and, on every screen but Playing, the small
# player above it. The page scrolls above it, and what is scrolled under it is hidden. The words are the English ones: the test runs in English.
BAR = ("playing", "sound", "sleep", "more")
OPEN_PLAYER = "open the player"
# the name a screen has as a heading
HEADINGS = {
    "sound": "sound",
    "sleep": "sleep",
    "more": "more",
    "queue": "queue",
    "rooms": "rooms",
    "favourites": "favourites",
    "alarms": "alarms",
    "automatic": "automatic profiles",
    "measure": "measure the room",
    "language": "language",
    "check": "check my system",
    "say": "say something",
    "backup": "backup",
    "seats": "seats",
    "blind": "blind test",
}


# What the tree of this window says (read from a real dump of the emulator): every node has clickable="false", whatever it is, because the
# screen reader's tree names what a control is by its role and not by a click listener. A button is a class android.widget.Button, a place
# of the bar and a heading are both class android.view.View with a name (content-desc), and the place that is open has selected="true".
# Nodes that are outside the view have the bounds [0,0][0,0].
def is_button(n):
    return n.get("class") == "android.widget.Button"


def is_view(n):
    return n.get("class") == "android.view.View"


def bar_items(found):
    """The four places of the bar: views named Playing, Sound, Sleep and More that stand in one row. {word: (node, rect)}, or None when
    there is no such row (the screens before a room, a measurement). A word that is also a heading is not one of them: a heading is not in
    that row, with the other three."""
    rows = {}
    for n in found:
        r = rect(n.get("bounds"))
        name = name_of(n).lower()
        if is_view(n) and name in BAR and r and r != (0, 0, 0, 0):
            rows.setdefault((r[1], r[3]), {}).setdefault(name, (n, r))
    whole = [k for k, row in rows.items() if set(row) == set(BAR)]
    if not whole:
        return None
    return rows[max(whole)]


def fixed_top(found):
    """Where the fixed area at the bottom starts: the top of the bar, or of the small player when there is one. None without a bar."""
    items = bar_items(found)
    if items is None:
        return None
    top = min(r[1] for _, r in items.values())
    for n in found:
        r = rect(n.get("bounds"))
        if is_button(n) and name_of(n).lower() == OPEN_PLAYER and r and r != (0, 0, 0, 0):
            top = min(top, r[1])
    return top


def on_the_page(n, r, top):
    """Is this control above the fixed area? (Everything is, when there is none.)"""
    return top is None or (r[1] + r[3]) // 2 < top


def past_the_clip(n, r):
    """down or up when the middle of the control lies below or above the page that clips it (the tree lists the first control past the edge,
    and it is not drawn there), else None."""
    clip = n.get("_clip")
    if not clip:
        return None
    left, top, right, bottom = (int(v) for v in clip.split(","))
    y = (r[1] + r[3]) // 2
    if y >= bottom:
        return "down"
    if y < top:
        return "up"
    return None


def is_named(name, wanted):
    """Does this control's name match one of the words? A word that ends in * matches every name that starts with what comes before it
    (a row of the queue is named with the song, which the test does not know: "1  *" is the first row)."""
    name = name.lower()
    return any(name == w or (w.endswith("*") and name.startswith(w[:-1])) for w in wanted)


def find(path, package, words):
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    top = fixed_top(found)
    for n in found:
        r = rect(n.get("bounds"))
        # a node out of the view has the bounds [0,0][0,0]: that is no place to tap
        if r and r != (0, 0, 0, 0) and is_wanted(n, wanted) and on_the_page(n, r, top) and past_the_clip(n, r) is None:
            print((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
            return 0
    return 1


def bar_place(path, package, word):
    found = nodes(path, package)
    if not found:
        return 2
    items = bar_items(found)
    if items is None or word.lower() not in items:
        return 1
    r = items[word.lower()][1]
    print((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
    return 0


def mini_place(path, package):
    """The small player's open button (the whole of it but its pause button): "x y" of its middle, 1 when there is none."""
    found = nodes(path, package)
    if not found:
        return 2
    for n in found:
        r = rect(n.get("bounds"))
        if is_button(n) and name_of(n).lower() == OPEN_PLAYER and r and r != (0, 0, 0, 0):
            print((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
            return 0
    return 1


def has_small_player(found):
    """Is the small player up? It is on every screen but Playing (the queue's page has it, though it selects Playing in the bar)."""
    return any(is_button(n) and name_of(n).lower() == OPEN_PLAYER and rect(n.get("bounds")) not in (None, (0, 0, 0, 0)) for n in found)


def screen_of(found):
    """Which screen is up, from what the tree says: its heading (a view with the name of the screen, above the fixed area), and for Playing,
    that the place of the bar named Playing is selected and the small player is not there. The queue's page selects Playing too, but it has
    the small player, and its heading: a page that does not say what it is is not taken for Playing. None when there is no bar or nothing tells."""
    items = bar_items(found)
    if items is None:
        return None
    top = fixed_top(found)
    # (the tree does not tell a heading from a view that has the same name: a room named exactly "Sound" or "Queue", shown as a name in a
    # View on the page, is taken for that screen's heading. The demo and the fake speaker have no such rooms, and the test only looks for the screen it just opened)
    names = {v: k for k, v in HEADINGS.items()}
    best = None
    for n in found:
        r = rect(n.get("bounds"))
        name = name_of(n).lower()
        if r and r != (0, 0, 0, 0) and is_view(n) and name in names and on_the_page(n, r, top):
            if best is None or r[1] < best[0]:
                best = (r[1], names[name])
    if best:
        return best[1]
    playing = items["playing"][0]
    return "playing" if playing.get("selected") == "true" and not has_small_player(found) else None


def which_screen(path, package):
    found = nodes(path, package)
    if not found:
        return 2
    shown = screen_of(found)
    if shown is None:
        return 1
    print(shown)
    return 0


def fixed_top_of(path, package):
    found = nodes(path, package)
    if not found:
        return 2
    print(fixed_top(found) or 0)
    return 0


# the middle of a control must lie between these shares of the screen's height to be tapped: the status bar is above, the
# navigation bar and the cut of the page are below, and a control that shows only a sliver at an edge has its middle outside
PAGE_TOP = 8
PAGE_BOTTOM = 93


EDIT_BOX = "@edittext"


def is_wanted(n, wanted):
    """Is this the control asked for: by its name, or (the word @edittext) as a text box, whatever it is named (a hint is often no name)."""
    return (EDIT_BOX in wanted and "EditText" in n.get("class", "")) or is_named(name_of(n), wanted)


def present(path, package, words):
    """0 when a control with one of these names is in the tree at all (also one that is out of view), else 1. For what must be gone."""
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    return 0 if any(is_wanted(n, wanted) for n in found) else 1


def state(path, package, words):
    """Print on or off for the first switch with one of these names: the tree has it as a toggle button that can be checked, and
    checked="true" is what a screen reader says is on. 1 when no such switch is in the tree (also when it is out of view)."""
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    for n in found:
        if n.get("checkable") == "true" and is_named(name_of(n), wanted):
            print("on" if n.get("checked") == "true" else "off")
            return 0
    return 1


def place(path, package, height, words):
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    items = bar_items(found)
    top = fixed_top(found)
    for n in found:
        if not is_wanted(n, wanted):
            continue
        r = rect(n.get("bounds"))
        if r is None:
            continue
        # a place of the bar is not a control of the page: the page's own control of that name is the one wanted ("sound" is in both)
        if items is not None and r in [v[1] for v in items.values()]:
            continue
        if r == (0, 0, 0, 0):
            print("unknown")
            return 3
        x, y = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
        # past the edge of the page that clips it, a control is not drawn: the page has to go on first
        past = past_the_clip(n, r)
        if past:
            print(past)
            return 3
        # under the fixed area at the bottom a control is hidden: it has to be scrolled up first, and is never tapped there
        if (top is not None and y >= top) or (top is None and y > height * PAGE_BOTTOM // 100):
            print("down")
            return 3
        # a page that clips has told above where it starts, and it starts under the status bar; the share of the height is only for a screen
        # without one (the status bar is 63 or 126 px tall depending on the emulator, so a share says "up" for a control the page shows)
        if "_clip" not in n and y < height * PAGE_TOP // 100:
            print("up")
            return 3
        print(x, y)
        return 0
    return 1


def text(path, package):
    found = nodes(path, package)
    if not found:
        return 2
    for n in found:
        if "EditText" in n.get("class", ""):
            print(n.get("text", ""))
            return 0
    return 1


LIVE = "WINDOW MANAGER DISPLAY CONTENTS"


def without_last_anr(window_dump):
    """dumpsys window starts with a copy of the system as it was at the last ANR (an app that did not answer, often the launcher
    while the emulator boots): the windows, then the display contents, policy and sessions, all upright, whatever the screen does
    now. The live state starts at the last display contents header."""
    if window_dump.lstrip().startswith("WINDOW MANAGER LAST ANR"):
        return LIVE + window_dump.rpartition(LIVE)[2]
    return window_dump


def bars(window_dump):
    """The frames the system gives the status bar and the navigation bar, as {name: [rect]}."""
    out = {}
    for line in without_last_anr(window_dump).splitlines():
        for name, pattern in BARS.items():
            if not pattern.search(line):
                continue
            for m in FRAME.finditer(line):
                r = tuple(int(g) for g in m.groups())
                if r[2] > r[0] and r[3] > r[1] and r not in out.setdefault(name, []):
                    out[name].append(r)
    return out


def meets(a, b):
    """Do two rectangles share any area?"""
    return min(a[2], b[2]) > max(a[0], b[0]) and min(a[3], b[3]) > max(a[1], b[1])


def tree_bars(found):
    """The bars as the window's own tree lists them (the decor's background views), as {name: [rect]}."""
    ids = {"android:id/statusBarBackground": "the status bar", "android:id/navigationBarBackground": "the navigation bar"}
    out = {}
    for n in found:
        name = ids.get(n.get("resource-id"))
        r = rect(n.get("bounds"))
        if name and r and r[2] > r[0] and r[3] > r[1] and r not in out.setdefault(name, []):
            out[name].append(r)
    return out


def edges(ui, window, package, orientation, density, needs=(), least=0):
    """needs: names of which at least one must be among the controls (the page is filled in: a known control is there); least: how many
    named controls the page must have. Both are 'not ready yet' (2) while the page is not there, so a page that is still reading the
    speaker is not taken for a checked one."""
    placed_all = placed(ui, package)
    if not placed_all:
        print("not ready: no window tree")
        return 2
    found = [n for n, _ in placed_all]
    # what is not drawn (outside the clip of the page, or empty bounds) is left out
    rects = [(n, r) for n, r in placed_all if r and rect(n.get("bounds"))]
    width = max(r[2] for _, r in rects)
    height = max(r[3] for _, r in rects)
    if (width > height) != (orientation == "landscape"):
        print(f"not ready: the screen is {width}x{height}, not {orientation} yet")
        return 2
    try:
        with open(window, errors="replace") as f:
            frames = bars(f.read())
    except OSError:
        frames = {}
    for name, fs in tree_bars(found).items():
        for f in fs:
            if f not in frames.setdefault(name, []):
                frames[name].append(f)
    if "the status bar" not in frames and density:
        # the system did not say: a status bar is 24 dp tall on every phone we know
        frames["the status bar"] = [(0, 0, width, int(24 * density / 160))]
        print(f"note: the system did not give the status bar's size, using 24 dp at {density} dpi")
    if "the navigation bar" not in frames:
        print("WARNING: no navigation bar frame was found, so only the status bar was checked (the bottom edge is not covered)")
    if not frames:
        print("could not read the size of the bars from the system, so nothing was checked")
        return 1
    # What the person reads or taps. The tree also lists what is scrolled out of sight, so each control is cut to the place the
    # window draws in first: only what is drawn can lie under a bar.
    area = drawing_area(ui, package) or (0, 0, width, height)
    content = []
    for n, r in rects:
        r = (max(r[0], area[0]), max(r[1], area[1]), min(r[2], area[2]), min(r[3], area[3]))
        if name_of(n) and r[2] > r[0] and r[3] > r[1] and (r[2] - r[0]) * (r[3] - r[1]) < 0.9 * width * height:
            content.append((n, r))
    if len(content) < max(3, least):
        print(f"not ready: only {len(content)} named controls in the tree, the page has at least {max(3, least)}")
        return 2
    names = {name_of(n).lower() for n, _ in content}
    if needs and not names & {w.lower() for w in needs}:
        print(f"not ready: none of {', '.join(needs)} is among the controls yet")
        return 2
    bad = [(name_of(n), r, bar) for n, r in content for bar, fs in frames.items() for f in fs if meets(r, f)]
    for label, r, bar in bad:
        print(f"'{label}' at {r} is drawn under {bar}")
    seen = ", ".join(f"{b} {fs}" for b, fs in frames.items())
    print(f"{len(content)} controls in {area} on a {width}x{height} screen, bars: {seen}")
    return 1 if bad else 0


# The keyboard as the system's insets list it: "InsetsSource id=3 type=ime frame=[..] visibleFrame=[..] visible=true" (Android 13 and
# later; Android 12 and older say type=ITYPE_IME). The input method's own window is not used: it can cover the whole screen.
IME = re.compile(r"\btype=(?:ime|ITYPE_IME)\b")
VISIBLE_FRAME = re.compile(r"visibleFrame=\[(\d+),(\d+)\]\[(\d+),(\d+)\]")
IME_SHOWING = re.compile(r"\bm(?:Is)?ImeShowing=true")


def ime_frames(window_dump):
    """The part of the screen the keyboard covers now: the frames of the keyboard's insets that are visible (the visible part when
    the system gives one), as [rect]. An empty frame, or one that is not visible, is a keyboard that is not up."""
    out = []
    for line in without_last_anr(window_dump).splitlines():
        if not IME.search(line) or "visible=true" not in line:
            continue
        m = VISIBLE_FRAME.search(line) or FRAME.search(line)
        if m:
            r = tuple(int(g) for g in m.groups())
            if r[2] > r[0] and r[3] > r[1] and r not in out:
                out.append(r)
    return out


def ime_showing(window_dump):
    """Does the system say the keyboard is showing (as it is now, not as it was at the last ANR)?"""
    return bool(IME_SHOWING.search(without_last_anr(window_dump)))


def above_ime(ui, window, package):
    """The focused text box must sit above the keyboard's frame, or what a person types is hidden. The window keeps clear of the
    keyboard's height itself (MainActivity.keepClearOfTheBars gives it as a number), so a box under it means the number did not arrive."""
    found = nodes(ui, package)
    if not found:
        print("not ready: no window tree")
        return 2
    boxes = [rect(n.get("bounds")) for n in found if "EditText" in n.get("class", "")]
    boxes = [b for b in boxes if b]
    if not boxes:
        print("not ready: no text box in the tree")
        return 2
    try:
        with open(window, errors="replace") as f:
            dump = f.read()
    except OSError:
        dump = ""
    frames = ime_frames(dump)
    if not frames:
        if ime_showing(dump):
            print("the system says the keyboard is showing but gave no frame for it, so the box could not be checked against it")
            return 1
        print("not ready: the system does not show a keyboard yet")
        return 2
    bad = [(b, f) for b in boxes for f in frames if meets(b, f)]
    for b, f in bad:
        print(f"the text box at {b} lies under the keyboard at {f}")
    print(f"{len(boxes)} text box(es) {boxes}, checked against the keyboard frame(s) {frames}: {'under it' if bad else 'all above'}")
    return 1 if bad else 0


def crash_lines(log, package):
    """The lines of a logcat dump that show our app crashing, whatever the way: a Java exception ("FATAL EXCEPTION" with our
    process on the next lines), or a signal or abort in the Rust library ("Fatal signal ... pid N (package)", or the crash
    report's own header, ">>> package <<<"). The same words from another app's process are not ours. The system saying our
    process has died (what the test asks for when it closes the window) is not a crash."""
    me = re.escape(package)
    # the manifest runs the player in a second process of ours, named "<package>:player": ":name" after the package is ours too, a
    # longer package name that only starts like ours is not
    me = me + r"(:\w+)?"
    signal = re.compile(r"Fatal signal \d+ \(\w+\).*\bpid \d+ \(" + me + r"\)")
    header = re.compile(r">>> " + me + r" <<<")
    process = re.compile(r"Process: " + me + r"(,|$)")
    lines = log.splitlines()
    found = []
    for i, line in enumerate(lines):
        if signal.search(line) or header.search(line):
            found.append(line.strip())
        elif "FATAL EXCEPTION" in line and any(process.search(x) for x in lines[i + 1:i + 4]):
            found.append(line.strip())
    return found


def crashes(path, package):
    """crashes <logcat.txt> <package>: 1 and the lines when the app crashed, 0 when it did not."""
    with open(path, errors="replace") as f:
        found = crash_lines(f.read(), package)
    for line in found:
        print(line)
    if not found:
        print(f"no crash of {package} in the log")
    return 1 if found else 0


def main(argv):
    try:
        if argv[0] == "crashes":
            return crashes(argv[1], argv[2])
        if argv[0] == "find":
            return find(argv[1], argv[2], argv[3:])
        if argv[0] == "place":
            return place(argv[1], argv[2], int(argv[3]), argv[4:])
        if argv[0] == "present":
            return present(argv[1], argv[2], argv[3:])
        if argv[0] == "state":
            return state(argv[1], argv[2], argv[3:])
        if argv[0] == "bar":
            return bar_place(argv[1], argv[2], argv[3])
        if argv[0] == "mini":
            return mini_place(argv[1], argv[2])
        if argv[0] == "screen":
            return which_screen(argv[1], argv[2])
        if argv[0] == "fixed-top":
            return fixed_top_of(argv[1], argv[2])
        if argv[0] == "text":
            return text(argv[1], argv[2])
        if argv[0] == "above-ime":
            return above_ime(argv[1], argv[2], argv[3])
        if argv[0] == "edges":
            return edges(argv[1], argv[2], argv[3], argv[4], int(argv[5]) if len(argv) > 5 else 0, tuple(argv[7:]), int(argv[6]) if len(argv) > 6 else 0)
    except IndexError:
        pass
    print(__doc__)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
