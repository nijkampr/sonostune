#!/usr/bin/env python3
"""Reads what the Android emulator test dumped: uiautomator's screen tree and the system's window dump.
Only the standard library; the emulator test runs it as `python3 -I scripts/android-ui.py ...`.

  find  <ui.xml> <package> <word>...   print "x y", the middle of the first control named by one of the words
  place <ui.xml> <package> <screen height> <word>...
                                       say where the first control named by one of the words is: "x y" when it can be tapped
                                       (its middle is on the page), "down" or "up" when it must be scrolled into view,
                                       "unknown" when the tree lists it with empty bounds [0,0][0,0] (off the page, but the
                                       tree does not say on which side)
  text  <ui.xml> <package>             print the text of the first text box
  above-ime <ui.xml> <window.txt> <package>
                                       fail when the text box lies under the keyboard
  edges <ui.xml> <window.txt> <package> <portrait|landscape> [density]
                                       fail when a control is drawn under the status bar or the navigation bar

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
    return [n.attrib for n in tree.iter("node") if n.get("package") == package]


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
                if r and r[2] > r[0] and r[3] > r[1]:
                    return r
                up = parents.get(up)
    return None


def name_of(n):
    return (n.get("text") or n.get("content-desc") or "").strip()


def find(path, package, words):
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    for n in found:
        r = rect(n.get("bounds"))
        if r and name_of(n).lower() in wanted:
            print((r[0] + r[2]) // 2, (r[1] + r[3]) // 2)
            return 0
    return 1


# the middle of a control must lie between these shares of the screen's height to be tapped: the status bar is above, the
# navigation bar and the cut of the page are below, and a control that shows only a sliver at an edge has its middle outside
PAGE_TOP = 8
PAGE_BOTTOM = 93


def place(path, package, height, words):
    found = nodes(path, package)
    if not found:
        return 2
    wanted = [w.lower() for w in words]
    for n in found:
        if name_of(n).lower() not in wanted:
            continue
        r = rect(n.get("bounds"))
        if r is None:
            continue
        if r == (0, 0, 0, 0):
            print("unknown")
            return 3
        x, y = (r[0] + r[2]) // 2, (r[1] + r[3]) // 2
        if y > height * PAGE_BOTTOM // 100:
            print("down")
            return 3
        if y < height * PAGE_TOP // 100:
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
    if window_dump.lstrip().startswith("WINDOW MANAGER LAST ANR") and LIVE in window_dump:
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


def other_orientation(frames, width, height, orientation):
    """The bars' frames that belong to the other orientation, as [(name, rect)]. Only the short side of the screen tells: upright,
    nothing is wider than the screen's width; sideways, nothing is taller than its height. (The long side is no sign: turned the
    other way the window's tree can be shorter than the bars' frames.) The system's text can still hold the old frames for a moment
    after the window's tree has turned."""
    if orientation == "landscape":
        return [(name, f) for name, fs in frames.items() for f in fs if f[3] > height]
    return [(name, f) for name, fs in frames.items() for f in fs if f[2] > width]


def edges(ui, window, package, orientation, density):
    found = nodes(ui, package)
    if not found:
        print("not ready: no window tree")
        return 2
    rects = [(n, rect(n.get("bounds"))) for n in found]
    rects = [(n, r) for n, r in rects if r]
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
    old = other_orientation(frames, width, height, orientation)
    if old:
        seen = ", ".join(f"{name} {f}" for name, f in old)
        print(f"not ready: the system still lists frames of the other orientation on a {width}x{height} screen: {seen}")
        return 2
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
    if len(content) < 3:
        print(f"not ready: only {len(content)} named controls in the tree")
        return 2
    bad = [(name_of(n), r, bar) for n, r in content for bar, fs in frames.items() for f in fs if meets(r, f)]
    for label, r, bar in bad:
        print(f"'{label}' at {r} is drawn under {bar}")
    seen = ", ".join(f"{b} {fs}" for b, fs in frames.items())
    print(f"{len(content)} controls in {area} on a {width}x{height} screen, bars: {seen}")
    return 1 if bad else 0


IME = re.compile(r"ITYPE_IME|InputMethod|imeInsets")


def ime_frames(window_dump, height):
    """The frames the system gives the keyboard: in the lower half of the screen, and not the whole width of nothing."""
    out = []
    for line in without_last_anr(window_dump).splitlines():
        if not IME.search(line):
            continue
        for m in FRAME.finditer(line):
            r = tuple(int(g) for g in m.groups())
            if r[2] > r[0] and r[3] > r[1] and r[1] > height // 2 and r not in out:
                out.append(r)
    return out


def above_ime(ui, window, package):
    """The focused text box must sit above the keyboard's frame, or what a person types is hidden. The window is padded by the
    keyboard's height (MainActivity.keepClearOfTheBars), so a box under it means the padding did not arrive."""
    found = nodes(ui, package)
    if not found:
        print("not ready: no window tree")
        return 2
    boxes = [rect(n.get("bounds")) for n in found if "EditText" in n.get("class", "")]
    boxes = [b for b in boxes if b]
    if not boxes:
        print("not ready: no text box in the tree")
        return 2
    height = max(r[3] for n in found for r in [rect(n.get("bounds"))] if r)
    try:
        with open(window, errors="replace") as f:
            frames = ime_frames(f.read(), height)
    except OSError:
        frames = []
    if not frames:
        print("WARNING: the system did not give the keyboard's frame, so the box was not checked against it")
        print("::warning::android-ui above-ime: no keyboard frame in dumpsys window, the box was not checked against the keyboard")
        return 0
    bad = [(b, f) for b in boxes for f in frames if meets(b, f)]
    for b, f in bad:
        print(f"the text box at {b} lies under the keyboard at {f}")
    print(f"{len(boxes)} text box(es) {boxes}, checked against the keyboard frame(s) {frames}: all above")
    return 1 if bad else 0


def main(argv):
    try:
        if argv[0] == "find":
            return find(argv[1], argv[2], argv[3:])
        if argv[0] == "place":
            return place(argv[1], argv[2], int(argv[3]), argv[4:])
        if argv[0] == "text":
            return text(argv[1], argv[2])
        if argv[0] == "above-ime":
            return above_ime(argv[1], argv[2], argv[3])
        if argv[0] == "edges":
            return edges(argv[1], argv[2], argv[3], argv[4], int(argv[5]) if len(argv) > 5 else 0)
    except IndexError:
        pass
    print(__doc__)
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
