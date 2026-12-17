#!/usr/bin/env python3
"""Check the maths of the Sonar/Trueplay biquad text form and show an encoder.

For study only. Do not send this output to a speaker.

Read docs/trueplay-reverse-engineering.md first. The facts below come from
2017 firmware (v7.1). They are NOT confirmed on current firmware (98.1), where
the speaker does not even list SetRoomCalibrationX. This script only does
arithmetic and prints text. It never contacts a speaker.

What it assumes, from 2017 firmware:
 - a `custom` biquad is b0,b1,b2,a1,a2 as 32-bit IEEE-754 floats
 - each is written as 8 hex digits, most significant byte first (big-endian)
 - a1 and a2 are read with their usual sign. This is likely, not proven: the
   one default value we have is consistent with it, but cannot rule out a
   sign flip inside the firmware.
 - the sample rate is 44100 Hz. This is a guess: it is the figure community
   sources give for Sonos DSP, and it is not confirmed. It only affects the
   magnitude check and the example encoder, not the text form.
"""
import struct, math

def hex8_to_float(h, be=True):
    b = bytes.fromhex(h)
    return struct.unpack(">f" if be else "<f", b)[0]

def float_to_hex8(x, be=True):
    return struct.pack(">f" if be else "<f", x).hex()

print("== 1. decode the 2017 firmware's default `custom` biquad ==")
default = ["3f800000", "bfe66666", "3f4f5c29", "bfe66666", "3f4f5c29"]
for be in (True, False):
    vals = [hex8_to_float(h, be) for h in default]
    print(f"  {'big' if be else 'little'}-endian -> {[round(v,4) for v in vals]}")

# Big-endian gives readable numbers (1.0, -1.8, 0.81); little-endian gives noise.
b0, b1, b2, a1, a2 = [hex8_to_float(h, True) for h in default]
print(f"\n  BE coeffs: b=[{b0},{b1},{b2}]  a=[1,{a1},{a2}]")

# Poles of z^2 + a1 z + a2, with a1,a2 taken as stored (the likely reading).
disc = a1*a1 - 4*a2
print(f"  poles of z^2+({a1})z+({a2}): disc={disc:.4f}", end="  ")
if disc < 0:
    r = math.sqrt(-disc)/2; re = -a1/2
    mag = math.hypot(re, r)
    print(f"-> complex, |pole|={mag:.4f} ({'stable' if mag<1 else 'UNSTABLE'})")
else:
    r1 = (-a1+math.sqrt(disc))/2; r2 = (-a1-math.sqrt(disc))/2
    print(f"-> real {r1:.4f}, {r2:.4f} ({'stable' if max(abs(r1),abs(r2))<1 else 'UNSTABLE'})")

# NOTE: 44100 Hz is a guess. It is the figure community sources give for Sonos DSP; the real sample rate is not confirmed.
def Hmag_db(b0,b1,b2,a1,a2,f,fs=44100):
    import cmath
    w = 2*math.pi*f/fs; z = cmath.exp(-1j*w)
    num = b0 + b1*z + b2*z*z
    den = 1 + a1*z + a2*z*z
    return 20*math.log10(abs(num/den))

print("  magnitude at 50/500/5000 Hz:",
      [round(Hmag_db(b0,b1,b2,a1,a2,f),3) for f in (50,500,5000)],
      "dB  (all ~0 => numerator==denominator => flat, which fits the usual sign; it does not prove it)")

print("\n== 2. encode an example biquad (arithmetic only, nothing is sent anywhere) ==")
# RBJ cookbook peaking EQ, e.g. a -4 dB cut at 62 Hz, Q=3
def peaking(f0, gain_db, Q, fs=44100):
    A = 10**(gain_db/40.0)
    w0 = 2*math.pi*f0/fs
    alpha = math.sin(w0)/(2*Q)
    cw = math.cos(w0)
    b0 = 1 + alpha*A; b1 = -2*cw;      b2 = 1 - alpha*A
    a0 = 1 + alpha/A; a1 = -2*cw;      a2 = 1 - alpha/A
    return [b0/a0, b1/a0, b2/a0, a1/a0, a2/a0]

bq = peaking(62.0, -4.0, 3.0)
print(f"  peaking(62Hz,-4dB,Q3) normalized b0,b1,b2,a1,a2 = {[round(v,6) for v in bq]}")
print(f"  verify gain at 62 Hz: {Hmag_db(*bq,62):+.2f} dB (expect ~-4)")

# The sign of a1 and a2 is not proven; this uses the likely reading (as is).
def encode_custom(bq):
    return ", ".join(float_to_hex8(x, True) for x in bq)

print(f"  custom value: {encode_custom(bq)}")

# round-trip check
rt = [hex8_to_float(h) for h in encode_custom(bq).split(", ")]
print(f"  round-trip max error: {max(abs(a-b) for a,b in zip(rt,bq)):.2e}")
