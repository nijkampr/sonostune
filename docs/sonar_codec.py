#!/usr/bin/env python3
"""Verify the firmware-derived Sonar/Trueplay biquad encoding and demo an encoder.

Confirmed-from-firmware facts (anacapad, v7.1):
 - each `custom` biquad = b0,b1,b2,a1,a2 as 32-bit IEEE-754 floats
 - serialized as "%8x, %8x, %8x, %8x, %8x" (8 hex digits per float, ", " delimiter)
 - byte order: the device is big-endian PowerPC; test both to be sure.
"""
import struct, math

def hex8_to_float(h, be=True):
    b = bytes.fromhex(h)
    return struct.unpack(">f" if be else "<f", b)[0]

def float_to_hex8(x, be=True):
    return struct.pack(">f" if be else "<f", x).hex()

print("== 1. decode the firmware's default `custom` biquad ==")
default = ["3f800000", "bfe66666", "3f4f5c29", "bfe66666", "3f4f5c29"]
for be in (True, False):
    vals = [hex8_to_float(h, be) for h in default]
    print(f"  {'big' if be else 'little'}-endian -> {[round(v,4) for v in vals]}")

# big-endian is the right one; interpret it
b0, b1, b2, a1, a2 = [hex8_to_float(h, True) for h in default]
print(f"\n  BE coeffs: b=[{b0},{b1},{b2}]  a=[1,{a1},{a2}]")

# is the default a stable, flat (identity) filter?
# denominator roots of z^2 + a1 z + a2  (using a1,a2 as stored)
disc = a1*a1 - 4*a2
print(f"  poles of z^2+({a1})z+({a2}): disc={disc:.4f}", end="  ")
if disc < 0:
    r = math.sqrt(-disc)/2; re = -a1/2
    mag = math.hypot(re, r)
    print(f"-> complex, |pole|={mag:.4f} ({'stable' if mag<1 else 'UNSTABLE'})")
else:
    r1 = (-a1+math.sqrt(disc))/2; r2 = (-a1-math.sqrt(disc))/2
    print(f"-> real {r1:.4f}, {r2:.4f} ({'stable' if max(abs(r1),abs(r2))<1 else 'UNSTABLE'})")

def Hmag_db(b0,b1,b2,a1,a2,f,fs=44100):
    import cmath
    w = 2*math.pi*f/fs; z = cmath.exp(-1j*w)
    num = b0 + b1*z + b2*z*z
    den = 1 + a1*z + a2*z*z
    return 20*math.log10(abs(num/den))

print("  magnitude at 50/500/5000 Hz:",
      [round(Hmag_db(b0,b1,b2,a1,a2,f),3) for f in (50,500,5000)],
      "dB  (all ~0 => numerator==denominator => identity/flat default)")

print("\n== 2. encode OUR OWN correction biquad (proof we can write the format) ==")
# RBJ cookbook peaking EQ, e.g. tame a +4 dB room mode at 62 Hz, Q=3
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

# serialize exactly like anacapad: "%8x, %8x, %8x, %8x, %8x"
# NOTE: firmware applies a sign transform to the two feedback terms between
# SOAP convention and DSP convention. Emit both so we can test which the box wants.
def encode_custom(bq, flip_a=False):
    b0,b1,b2,a1,a2 = bq
    if flip_a:
        a1,a2 = -a1,-a2
    return ", ".join(float_to_hex8(x, True) for x in (b0,b1,b2,a1,a2))

print(f"  custom value (as-is):   {encode_custom(bq)}")
print(f"  custom value (a1,a2 negated): {encode_custom(bq, flip_a=True)}")

# round-trip check
rt = [hex8_to_float(h) for h in encode_custom(bq).split(", ")]
print(f"  round-trip max error: {max(abs(a-b) for a,b in zip(rt,bq)):.2e}")
