#!/usr/bin/env python3
"""
Trueplay coefficient blob analyzer.

Feed it the raw value of RoomCalibrationCoefficients (or the Coefficients arg of
SetRoomCalibrationX), exactly as the speaker reports it. It figures out the most
likely encoding and dumps candidate numeric interpretations so we can recognise
biquads / FIR taps / a correction curve.

Usage:
    python3 decode_coeff.py --file blob.txt
    python3 decode_coeff.py --str '<the blob>'
    echo '<blob>' | python3 decode_coeff.py

Run with: python3 -I decode_coeff.py   (we only read data as arguments)
"""
import argparse, base64, binascii, json, math, struct, sys, re
from collections import Counter

def load():
    ap = argparse.ArgumentParser()
    ap.add_argument("--file")
    ap.add_argument("--str")
    a = ap.parse_args()
    if a.file:
        with open(a.file, "rb") as f:
            return f.read().decode("utf-8", "replace").strip()
    if a.str is not None:
        return a.str.strip()
    return sys.stdin.read().strip()

def charset_report(s):
    c = Counter(s)
    printable = sum(v for k, v in c.items() if 32 <= ord(k) < 127)
    print(f"length (chars): {len(s)}")
    print(f"distinct chars: {len(c)}")
    top = ", ".join(f"{repr(k)}:{v}" for k, v in c.most_common(12))
    print(f"most common: {top}")
    classes = {
        "base64-std": re.fullmatch(r"[A-Za-z0-9+/]+={0,2}", s) is not None,
        "base64-url": re.fullmatch(r"[A-Za-z0-9_-]+={0,2}", s) is not None,
        "hex": re.fullmatch(r"[0-9a-fA-F]+", s) is not None and len(s) % 2 == 0,
        "csv-floats": re.fullmatch(r"[-+0-9.eE,;:\s]+", s) is not None and ("," in s or ";" in s),
        "looks-json": s.lstrip().startswith(("{", "[")),
    }
    print("plausible encodings: " + ", ".join(k for k, v in classes.items() if v) or "(none obvious)")
    return classes

def try_decode_bytes(s, classes):
    out = []
    if classes["base64-std"] or classes["base64-url"]:
        for name, alt in (("base64-std", "+/"), ("base64-url", "-_")):
            try:
                t = s
                pad = (-len(t)) % 4
                t = t + "=" * pad
                b = base64.b64decode(t.translate(str.maketrans(alt, "+/")), validate=False)
                out.append((name, b))
            except (binascii.Error, ValueError):
                pass
    if classes["hex"]:
        try:
            out.append(("hex", bytes.fromhex(s)))
        except ValueError:
            pass
    return out

def interpret_bytes(name, b):
    print(f"\n=== bytes via {name}: {len(b)} bytes ===")
    print("head hexdump:")
    for i in range(0, min(64, len(b)), 16):
        chunk = b[i:i+16]
        hexs = " ".join(f"{x:02x}" for x in chunk)
        asc = "".join(chr(x) if 32 <= x < 127 else "." for x in chunk)
        print(f"  {i:04x}  {hexs:<48}  {asc}")
    # magic?
    if b[:4] in (b"RIFF", b"\x89PNG", b"PK\x03\x04", b"\x1f\x8b"):
        print(f"  !! known magic: {b[:4]!r}")
    # try float32 / float64 / int16 arrays if length divides cleanly
    for sz, fmt, label in ((4, "<f", "float32-LE"), (4, ">f", "float32-BE"),
                            (8, "<d", "float64-LE"), (2, "<h", "int16-LE")):
        if len(b) % sz == 0 and len(b) >= sz:
            n = len(b) // sz
            if n > 4096:
                continue
            vals = list(struct.unpack(f"{'<' if 'LE' in label or 'BE' not in label else '>'}{n}{fmt[-1]}", b)) if False else \
                   [struct.unpack(fmt, b[i*sz:(i+1)*sz])[0] for i in range(n)]
            finite = [v for v in vals if isinstance(v, float) and math.isfinite(v)]
            sane = len(finite) == len(vals) and (not finite or max(abs(v) for v in finite) < 1e6)
            flag = "  <-- plausible (all finite, bounded)" if ("float" in label and sane) else ""
            preview = ", ".join(f"{v:.5g}" if isinstance(v, float) else str(v) for v in vals[:10])
            print(f"  as {label}: {n} values{flag}\n     first: [{preview}]")
            if "float" in label and sane and n >= 5:
                biquad_sanity(vals)

def interpret_text(s, classes):
    if classes["csv-floats"]:
        nums = re.split(r"[,;:\s]+", s.strip())
        parsed = []
        for n in nums:
            if n == "":
                continue
            try:
                parsed.append(float(n))
            except ValueError:
                parsed.append(None)
        good = [x for x in parsed if x is not None]
        print(f"\n=== as delimited numbers: {len(parsed)} tokens, {len(good)} parse as float ===")
        print("  first 20:", good[:20])
        # biquad check: groups of 5 (b0,b1,b2,a1,a2) or 6
        for g in (5, 6):
            if len(good) % g == 0:
                print(f"  divisible into {len(good)//g} groups of {g} (possible biquads)")
        if len(good) >= 5:
            biquad_sanity(good)
    if classes["looks-json"]:
        try:
            j = json.loads(s)
            print("\n=== parsed as JSON ===")
            print("  top-level type:", type(j).__name__)
            if isinstance(j, dict):
                print("  keys:", list(j.keys()))
        except json.JSONDecodeError as e:
            print("  (not valid JSON:", e, ")")

def biquad_sanity(vals, fs=44100):
    """We now KNOW Trueplay fits a cascade of up to 16 biquad sections,
    minimum-phase, likely per driver/channel. So: try to read `vals` as that,
    evaluate the magnitude response 20 Hz..20 kHz, and report whether it looks
    like a plausible room correction (gentle dB range). The winning layout is
    the format."""
    import math, cmath
    n = len(vals)
    best = None
    for nch in (1, 2, 3, 4):
        if n % nch:
            continue
        per = n // nch
        for secw, has_a0 in ((5, False), (6, True)):
            if per % secw:
                continue
            nsec = per // secw
            if not (1 <= nsec <= 16):
                continue
            sections, ok = [], True
            for s in range(nsec):
                c = vals[s * secw:(s + 1) * secw]
                if has_a0:
                    b0, b1, b2, a0, a1, a2 = c
                    if a0 == 0:
                        ok = False; break
                    b0, b1, b2, a1, a2 = (x / a0 for x in (b0, b1, b2, a1, a2))
                else:
                    b0, b1, b2, a1, a2 = c
                sections.append((b0, b1, b2, a1, a2))
            if not ok:
                continue
            peak, dip = -1e9, 1e9
            for k in range(80):
                f = 20.0 * (1000.0 ** (k / 79.0))
                w = 2 * math.pi * f / fs
                z = cmath.exp(-1j * w)
                H = 1 + 0j
                for (b0, b1, b2, a1, a2) in sections:
                    den = 1 + a1 * z + a2 * z * z
                    H *= (b0 + b1 * z + b2 * z * z) / (den if den != 0 else 1e-12)
                mag = abs(H)
                if mag > 0:
                    db = 20 * math.log10(mag)
                    peak, dip = max(peak, db), min(dip, db)
            room_like = (-30 < dip) and (peak < 30) and (peak - dip > 0.3)
            tag = "  <== PLAUSIBLE room EQ" if room_like else ""
            line = (f"     biquad guess: {nch}ch x {nsec} sec x {secw}coef "
                    f"(a0 {'incl' if has_a0 else '=1'}): response {dip:+.1f}..{peak:+.1f} dB{tag}")
            print(line)
            if room_like and (best is None or abs(peak - dip) > best[0]):
                best = (abs(peak - dip), line)
    if best:
        print("     ^ most likely layout above")


def main():
    s = load()
    print("#" * 70)
    print("RAW (first 200 chars):")
    print(s[:200])
    print("#" * 70)
    classes = charset_report(s)
    for name, b in try_decode_bytes(s, classes):
        interpret_bytes(name, b)
    interpret_text(s, classes)
    print("\nDone. Look for: all-finite bounded float arrays (FIR/curve),")
    print("groups of 5-6 floats (biquads), or a WAV/structured header in the hexdump.")

if __name__ == "__main__":
    main()
