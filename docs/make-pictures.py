"""Draw the README pictures for sonostune in the app's own look.

All text is turned into outlines from the bundled fonts, so the pictures look
the same on every machine (GitHub shows SVGs as images, without web fonts).
"""
import math
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

FONTS = sys.argv[1]
OUT = sys.argv[2]

INK, INK2, LINE, PAPER, MUTED, ACCENT, DEEP, DIM = (
    "#0A0B0D", "#121417", "#23262B", "#F2F3F5", "#8A9099", "#4DD6FF", "#1E7FA6", "#3A3F47")

archivo = instantiateVariableFont(TTFont(f"{FONTS}/Archivo-Variable.ttf"), {"wght": 900, "wdth": 125})
mono = TTFont(f"{FONTS}/JetBrainsMono-Regular.ttf")
inter = TTFont(f"{FONTS}/Inter-Regular.ttf")


def text(font, s, x, y, size, fill, track=0.0, anchor="start", extra=""):
    """One line of text as a filled path. `track` is letter spacing in em."""
    gs = font.getGlyphSet()
    cmap = font.getBestCmap()
    upm = font["head"].unitsPerEm
    scale = size / upm
    hmtx = font["hmtx"]
    names = [cmap.get(ord(c), ".notdef") for c in s]
    width = sum(hmtx[n][0] for n in names) * scale + track * size * max(len(s) - 1, 0)
    if anchor == "middle":
        x -= width / 2
    elif anchor == "end":
        x -= width
    pen = SVGPathPen(gs)
    cx = x
    for n in names:
        tp = TransformPen(pen, (scale, 0, 0, -scale, cx, y))
        gs[n].draw(tp)
        cx += hmtx[n][0] * scale + track * size
    d = pen.getCommands()
    return f'<path d="{d}" fill="{fill}"{extra}/>' if d else ""


def label(s, x, y, size=11, fill=MUTED, anchor="start", extra=""):
    return text(mono, s.upper(), x, y, size, fill, 0.08, anchor, extra)


def display(s, x, y, size, fill=PAPER, anchor="start"):
    return text(archivo, s.upper(), x, y, size, fill, 0.0, anchor)


def body(s, x, y, size=14, fill=PAPER, anchor="start"):
    return text(inter, s, x, y, size, fill, 0.0, anchor)


REDUCED = "@media (prefers-reduced-motion: reduce){*{animation:none!important}}"


def svg(w, h, inner, css, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" '
            f'role="img" aria-label="{title}"><title>{title}</title>'
            f'<style>{css}{REDUCED}</style>'
            f'<rect width="{w}" height="{h}" fill="{INK}"/>{inner}</svg>\n')


# ---------------------------------------------------------------- hero
def hero():
    W, H = 880, 240
    out = []
    out.append(f'<rect x="0.5" y="0.5" width="{W-1}" height="{H-1}" fill="none" stroke="{LINE}"/>')
    out.append(label("a local sonos client", 40, 52))
    out.append(display("sonostune", 38, 128, 74))
    out.append(body("Tune a Sonos speaker from your computer,", 40, 170, 17, PAPER))
    out.append(body("and see what Trueplay changed in your room.", 40, 194, 17, MUTED))
    # an equaliser: thin bars along the right, breathing at different speeds
    bars = []
    n, x0, base, step = 26, 560, 200, 11
    for i in range(n):
        h = 18 + 70 * (0.5 + 0.5 * math.sin(i * 0.55)) * (0.6 + 0.4 * math.cos(i * 0.21))
        dur = 1.6 + (i * 37 % 11) / 10
        delay = -(i * 0.23 % dur)
        colour = ACCENT if i % 5 == 2 else DIM
        bars.append(f'<rect class="b" x="{x0 + i*step}" y="{base-h:.1f}" width="5" height="{h:.1f}" fill="{colour}" '
                    f'style="animation-duration:{dur:.2f}s;animation-delay:{delay:.2f}s"/>')
    out.append(f'<line x1="{x0-6}" y1="{base+0.5}" x2="{x0+n*step}" y2="{base+0.5}" stroke="{LINE}"/>')
    out.extend(bars)
    css = (".b{transform-box:fill-box;transform-origin:50% 100%;animation:eq ease-in-out infinite alternate}"
           "@keyframes eq{0%{transform:scaleY(.35)}100%{transform:scaleY(1)}}")
    return svg(W, H, "".join(out), css, "sonostune: tune a Sonos speaker from your computer")


# ---------------------------------------------------------------- the measurement
def curve_points():
    """An illustrative correction: a room-mode cut in the bass, a gentle lift
    in the presence region, a small top-end trim. Not anyone's real room."""
    pts = []
    f = 50.0
    while f <= 16000:
        lf = math.log10(f)
        y = (-5.5 * math.exp(-((lf - math.log10(85)) / 0.12) ** 2)
             + 2.2 * math.exp(-((lf - math.log10(160)) / 0.08) ** 2)
             + 2.6 * math.exp(-((lf - math.log10(2800)) / 0.22) ** 2)
             - 1.8 * math.exp(-((lf - math.log10(11000)) / 0.15) ** 2)
             + 0.35 * math.sin(lf * 23))
        real = abs(y) > 1.1
        pts.append((f, y, real))
        f *= 2 ** (1 / 6)
    return pts


def measure():
    W, H = 880, 420
    out = []
    out.append(f'<rect x="0.5" y="0.5" width="{W-1}" height="{H-1}" fill="none" stroke="{LINE}"/>')
    out.append(label("how the measurement works", 40, 44))

    # the passes, left to right
    segs = [("room", "quiet")] + [("on", "trueplay"), ("off", "trueplay")] * 3
    x, y, h, gap = 40, 66, 54, 6
    seg_w = (W - 80 - gap * (len(segs) - 1)) / len(segs)
    for i, (name, sub) in enumerate(segs):
        sx = x + i * (seg_w + gap)
        on = name == "on"
        fill = "rgba(77,214,255,0.10)" if on else INK2
        out.append(f'<rect class="seg s{i}" x="{sx:.1f}" y="{y}" width="{seg_w:.1f}" height="{h}" fill="{fill}" stroke="{LINE}"/>')
        out.append(label(name, sx + 12, y + 24, 13, ACCENT if on else PAPER))
        out.append(label(sub, sx + 12, y + 42, 9, MUTED))
    # the noise under the passes (not during the quiet room)
    nx0 = x + seg_w + gap
    pts = []
    k = 0
    xx = nx0
    while xx <= W - 40:
        k += 1
        v = math.sin(k * 12.9898) * 43758.5453
        v = (v - math.floor(v)) * 2 - 1
        pts.append(f"{xx:.1f},{y + h + 22 + v * 7:.1f}")
        xx += 3
    out.append(f'<polyline points="{" ".join(pts)}" fill="none" stroke="{DIM}" stroke-width="1"/>')
    out.append(label("pink noise from the speaker", nx0, y + h + 48, 9))
    out.append(label("the room alone", x, y + h + 48, 9))
    # the playhead, sweeping across all passes
    out.append(f'<g class="head"><line x1="{x}" y1="{y-8}" x2="{x}" y2="{y+h+32}" stroke="{ACCENT}" stroke-width="2"/>'
               f'<rect x="{x-4}" y="{y-12}" width="8" height="8" fill="{ACCENT}"/></g>')

    # the chart
    cx0, cx1, cy0, cy1 = 80, W - 40, 196, 372
    mid = (cy0 + cy1) / 2
    span = 8.0  # dB from the middle to the edge

    def X(f):
        return cx0 + (math.log10(f) - math.log10(50)) / (math.log10(16000) - math.log10(50)) * (cx1 - cx0)

    def Y(db):
        return mid - db / span * (cy1 - cy0) / 2

    out.append(f'<rect x="{cx0}" y="{cy0}" width="{cx1-cx0}" height="{cy1-cy0}" fill="{INK2}" stroke="{LINE}"/>')
    for f, t in [(100, "100"), (1000, "1k"), (10000, "10k")]:
        out.append(f'<line x1="{X(f):.1f}" y1="{cy0}" x2="{X(f):.1f}" y2="{cy1}" stroke="{LINE}"/>')
        out.append(label(t, X(f), cy1 + 18, 10, MUTED, "middle"))
    for db in (-6, 6):
        out.append(f'<line x1="{cx0}" y1="{Y(db):.1f}" x2="{cx1}" y2="{Y(db):.1f}" stroke="{LINE}"/>')
        out.append(label(f"{db:+d} dB", cx0 - 8, Y(db) + 4, 10, MUTED, "end"))
    out.append(f'<line x1="{cx0}" y1="{mid}" x2="{cx1}" y2="{mid}" stroke="{DIM}" stroke-dasharray="3 4"/>')
    out.append(label("0", cx0 - 8, mid + 4, 10, MUTED, "end"))
    out.append(label("hz", cx1, cy1 + 18, 10, MUTED, "end"))
    out.append(label("on minus off: what trueplay changed", cx0, cy0 - 12, 10, PAPER))
    # legend, top right of the chart
    lx = cx1 - 250
    out.append(f'<circle cx="{lx}" cy="{cy0-16}" r="4" fill="{ACCENT}"/>')
    out.append(label("real change", lx + 10, cy0 - 12, 10, PAPER))
    out.append(f'<circle cx="{lx+122}" cy="{cy0-16}" r="4" fill="{INK}" stroke="{MUTED}"/>')
    out.append(label("within the noise", lx + 132, cy0 - 12, 10, MUTED))

    pts = curve_points()
    d = "M" + " L".join(f"{X(f):.1f},{Y(v):.1f}" for f, v, _ in pts)
    out.append(f'<path class="curve" d="{d}" fill="none" stroke="{ACCENT}" stroke-width="2" pathLength="1"/>')
    for i, (f, v, real) in enumerate(pts):
        style = f'fill="{ACCENT}"' if real else f'fill="{INK2}" stroke="{MUTED}"'
        out.append(f'<circle class="dot" cx="{X(f):.1f}" cy="{Y(v):.1f}" r="3.2" {style} '
                   f'style="animation-delay:{i*0.025:.3f}s"/>')

    T = 12  # one loop
    # playhead: 0 to 55% sweeps the passes, then the curve draws, holds, fades
    css = (f".head{{animation:sweep {T}s linear infinite}}"
           f"@keyframes sweep{{0%{{transform:translateX(0);opacity:1}}55%{{transform:translateX({W-80}px);opacity:1}}"
           f"60%,100%{{transform:translateX({W-80}px);opacity:0}}}}"
           f".curve{{stroke-dasharray:1;stroke-dashoffset:1;animation:draw {T}s ease-out infinite}}"
           f"@keyframes draw{{0%,55%{{stroke-dashoffset:1;opacity:1}}72%,92%{{stroke-dashoffset:0;opacity:1}}100%{{stroke-dashoffset:0;opacity:0}}}}"
           f".dot{{animation:pop {T}s ease-out infinite;opacity:0}}"
           f"@keyframes pop{{0%,62%{{opacity:0}}74%,92%{{opacity:1}}100%{{opacity:0}}}}")
    # under reduced motion: show the finished picture
    css += ("@media (prefers-reduced-motion: reduce){.curve{stroke-dashoffset:0}.dot{opacity:1}"
            f".head{{opacity:0}}}}")
    return svg(W, H, "".join(out), css, "How the measurement works: Trueplay switches on and off under pink noise, and the difference is the curve")


# ---------------------------------------------------------------- architecture
def architecture():
    W, H = 880, 400
    out = []
    out.append(f'<rect x="0.5" y="0.5" width="{W-1}" height="{H-1}" fill="none" stroke="{LINE}"/>')
    out.append(label("how it is built: ports and adapters", 40, 44))

    def box(x, y, w, h, title, lines, accent=False, fill=INK2):
        o = [f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" stroke="{ACCENT if accent else LINE}"/>']
        o.append(display(title, x + 16, y + 32, 18, ACCENT if accent else PAPER))
        for i, t in enumerate(lines):
            o.append(body(t, x + 16, y + 58 + i * 20, 13, MUTED))
        return "".join(o)

    # ui on the left
    out.append(box(40, 90, 190, 230, "ui", ["the window", "the command line", "", "both call the", "same use cases"]))
    # app in the middle, the domain inside it
    out.append(box(300, 90, 290, 230, "app", ["use cases: connect, change,", "undo, profiles, play, measure"]))
    out.append(box(324, 176, 242, 122, "domain", ["settings, profiles, state,", "the measurement maths.", "no network, no files."],
                   accent=True, fill=INK))
    # adapters on the right, one per port
    adapters = [("speaker", "UPnP on port 1400"), ("settings folder", "profiles, undo, curves"),
                ("file server", "media for the speaker"), ("microphone", "for the measurement")]
    ax, ay, aw, ah, agap = 660, 90, 180, 50, 10
    for i, (t, s) in enumerate(adapters):
        yy = ay + i * (ah + agap)
        out.append(f'<rect x="{ax}" y="{yy}" width="{aw}" height="{ah}" fill="{INK2}" stroke="{LINE}"/>')
        out.append(label(t, ax + 14, yy + 21, 11, PAPER))
        out.append(body(s, ax + 14, yy + 39, 12, MUTED))
        py = yy + ah / 2
        # the port: a square on the app's edge
        out.append(f'<rect x="{590-5}" y="{py-5}" width="10" height="10" fill="{INK}" stroke="{ACCENT}"/>')
        out.append(f'<line class="flow" x1="{ax}" y1="{py}" x2="{596}" y2="{py}" stroke="{ACCENT}" stroke-width="1.5" '
                   f'style="animation-delay:{-i*0.3:.1f}s"/>')
    out.append(label("adapters", ax, 78, 10))
    out.append(label("ports", 590, 78, 10, MUTED, "middle"))
    # ui calls app
    out.append(f'<line class="flow" x1="230" y1="205" x2="300" y2="205" stroke="{ACCENT}" stroke-width="1.5"/>')
    out.append(f'<path d="M292,200 L300,205 L292,210" fill="none" stroke="{ACCENT}" stroke-width="1.5"/>')
    out.append(label("adapters plug into the app's ports. the domain depends on nothing.", 40, 360, 11, MUTED))
    css = (".flow{stroke-dasharray:4 6;animation:flow 1.2s linear infinite}"
           "@keyframes flow{to{stroke-dashoffset:-20}}")
    return svg(W, H, "".join(out), css, "How sonostune is built: ui, app and domain, with adapters behind ports")


for name, fn in [("hero", hero), ("measurement", measure), ("architecture", architecture)]:
    with open(f"{OUT}/{name}.svg", "w") as fh:
        fh.write(fn())
    print(name)
