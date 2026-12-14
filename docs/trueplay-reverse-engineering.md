# Sonos Trueplay ("Sonar") reverse engineering: how it works, how it is stored, and how to apply it yourself

Status: the mechanism and the storage format are solved. The last two small
unknowns (exact set/section element names on modern firmware, and nothing else
of consequence) are resolved by one `getDSP` read from a real speaker, which
needs no iPhone.

There is no feature called "True Sound". The thing you meant is Trueplay
**Advanced Tuning** (the wave-the-iPhone-around version). Sonos's internal name
for the whole room-correction subsystem is **Sonar**.

---

## 1. The answer in five lines

1. Trueplay is automated parametric-EQ room correction. The clever part is the measurement front end, not the DSP.
2. It is iPhone-only because Sonos ships a per-iOS-model microphone calibration curve. Android mics vary too much, so they refuse to guarantee it. The microphone is the moat.
3. A tune: the speaker loops a periodic chirp test tone (a FLAC it serves itself), the phone records many positions, computes the room response against a per-product target curve, fits a biquad cascade, and pushes the result to the speaker. The math runs on the phone, not in the cloud.
4. The result is stored on the speaker as a DSP "block" document of `custom` biquad filters, written with the UPnP action `SetRoomCalibrationX`, persisted to `/jffs/sonarEQ.xml`.
5. Each biquad is five IEEE-754 float32 coefficients (b0,b1,b2,a1,a2), printed as 8 hex digits big-endian, comma separated. You already have the write path in sonostune; the only missing piece was this encoding.

---

## 2. How Trueplay works (mechanism)

### 2.1 Why iPhone only
Sonos's own audio lead (Tim Sheen) states it plainly on their engineering blog:
"We measure every new iOS device and create a Trueplay calibration curve for
it" and "Even iOS device models are sufficiently different from one another to
require individual microphone calibration curves." Acoustic measurement needs a
microphone whose frequency response is known. Apple ships a small, controlled
set of devices; Android is thousands of mics that vary by model, production run
and carrier. So Sonos authors a calibration curve per iOS model and bundles it
in the iOS app.

The crack in the moat: **Quick Tune** uses the speaker's own built-in
microphones, so it needs no phone-mic curve. The iPhone requirement is specific
to **Advanced Tuning**, which uses the phone mic while you walk the room.

### 2.2 The measurement
Confirmed from the blog and from firmware strings:
- The test tone is a file the speaker serves itself: `x-rincon-sonarcal:testtone.flac`, with a `leader.ogg` intro and `complete.ogg` chime. The speaker enters a special transport mode `x-rincon-configmode:sonar-calibrate-tone`.
- The tone is periodic and contains a chirp. For a single (mono) product the period is about 1/3 second; it plays ~45 seconds (150+ periods). Stereo pairs double it.
- Advanced tuning: you wave the phone up and down through the room. Each period yields one impulse response. The app gates each chunk on signal-to-noise, uses the accelerometer to confirm you are moving, and discards bad chunks.
- Positions are averaged as power-spectral-density (so near-speaker spots do not dominate), then compared to a non-flat, per-product target ("house") curve.

### 2.3 Where the math runs
On the phone. Blog: "When it's done, the coefficients are transmitted to the
speaker." No cloud round trip is required to compute the filter.

Caveat from firmware: there IS a Sonar web service. Strings in the speaker
daemon reference `https://sonar.ws.sonos.com` and config keys
`O_SONAR_SERVER_URL`, `O_SONAR_CALIBRATION_ID`, `O_SONAR_GAIN_ID`,
`O_SONAR_DATA_UPLOAD_URL`. So measurement data and calibration IDs can be
uploaded to / fetched from Sonos (for storage, sharing across devices, and gain
tables). The live filter computation is on the phone, but the cloud is involved
in identity and data upload. For your purposes this does not matter: you never
need the cloud, because you write the filter locally.

### 2.4 The filter form
Trueplay computes an FIR correction, then fits it to the speaker's built-in
parametric EQ (the blog says "sixteen filters"), minimum phase, discarding phase
information. The on-device format is a biquad cascade (2nd-order IIR sections).
Patents corroborate: US9860670 (Sheen/Sonos) says "the calibration data may
include the parameters to implement the filters (e.g., as the coefficients of a
bi-quad filter)" and "Filters may be applied per audio driver." The "16" is the
typical/maximum section count, not a hard requirement of the wire format.

---

## 3. How it is stored on the speaker

### 3.1 The transport (UPnP, RenderingControl)
You already use this in sonostune. For completeness:
- Service `RenderingControl`, control at `/MediaRenderer/RenderingControl/Control`, events at `/MediaRenderer/RenderingControl/Event`.
- `GetRoomCalibrationStatus(InstanceID)` returns `RoomCalibrationEnabled`, `RoomCalibrationAvailable`.
- `SetRoomCalibrationStatus(InstanceID, RoomCalibrationEnabled)` toggles it on/off.
- `SetRoomCalibrationX(InstanceID, CalibrationID, Coefficients, CalibrationMode)` writes a full calibration. This is the one that matters.
- The speaker reports `RoomCalibrationID`, `RoomCalibrationCoefficients`, `RoomCalibrationCalibrationMode` only inside the `LastChange` event (there is no Get for the coefficients). That is why sonostune reads them from the event.
- The zone topology also carries an integer `RoomCalibrationState` enum: 1 = home theater, 4 = calibrated/normal, 5 = stereo-pair channel.

Internally these map to "Sonar": the event XML uses `<SonarEnabled val=...>` and
`<SonarCalibrationAvailable val=...>`; the SOAP layer renames them
RoomCalibration*.

### 3.2 CalibrationMode
Firmware-confirmed: the handler rejects anything that is not **`spectral`** or
**`spatial`** ("Sonar CalibrationMode argument must be spectral or spatial").
- `spectral` = the frequency-response EQ (what you want). Works on every product.
- `spatial` = timing/delay/phase correction, and "spatial calibration for all-in-one speakers not implemented": it is for soundbars / home theater only.

### 3.3 The Coefficients blob is a DSP "block" document
`SetRoomCalibrationX` passes the `Coefficients` string straight into the same
parser the speaker uses for its hidden `/putDSP` debug endpoint ("Will run
putDSP on %s block"). It is NOT base64 and NOT a bare number list. It is a small
XML document describing a filter block. The authoritative grammar comes from the
device's own DSP UI (`configDSP.js`, shipped in firmware) plus the daemon's
string table:

```xml
<block>
  <id>SomeBlockId</id>              <!-- the DSP block the calibration targets -->
  <mode>Active</mode>               <!-- one of: Off | Mute | Bypass | Active -->
  <parameter>
    <chan_0_set>                    <!-- one "set" per channel/driver -->
      <section>                     <!-- a section groups filters -->
        <param name="filter_0_0" value="custom,3f800000,bfe66666,3f4f5c29,bfe66666,3f4f5c29"/>
        <param name="filter_0_1" value="custom,...,...,...,...,..."/>
        <!-- up to ~16 custom sections per channel -->
      </section>
    </chan_0_set>
    <chan_1_set> ... </chan_1_set>  <!-- second channel if stereo -->
  </parameter>
</block>
```

Rules, all confirmed from `configDSP.js` and the daemon:
- The hierarchy is `block > parameter > <set> > <section> > <param>`. Set elements are named like `chan_%d_set`; param names are `filter_<set>_<section>` (the daemon reads the set and section numbers out of the param name).
- Each `<param value>` is a comma-separated list whose FIRST token is the filter type, then its values. For Trueplay the type is `custom` (a raw biquad); other known types the engine accepts: `highpass2/1`, `lowpass2/1`, `shelving bandpass`, `lfshelf`, `hfshelf`, `bandpassQ`, `allpass`, `bass1`, `treble1`, `loudness`, `blank`, `mute`.
- For `custom` the five values are `b0,b1,b2,a1,a2`, each a 32-bit IEEE-754 float encoded as 8 hex digits, big-endian (the device is big-endian; confirmed by decoding the shipped default).
- a0 is implied to be 1. The stored `a1,a2` are the standard transfer-function denominator coefficients of `H(z) = (b0 + b1 z^-1 + b2 z^-2) / (1 + a1 z^-1 + a2 z^-2)`. Proof: the shipped default `3f800000,bfe66666,3f4f5c29,bfe66666,3f4f5c29` decodes to b=[1,-1.8,0.81], a=[1,-1.8,0.81], i.e. numerator == denominator == a flat (identity) filter with a double pole at 0.9. So you write a1,a2 with the same sign as a normal biquad design (no negation). The daemon applies its own internal sign transform after parsing; that is its problem, not yours.
- The whole Coefficients string is bounded to under 10000 bytes and parsed by a hand-rolled XML parser (no expat), so keep it small and well formed.
- Because the value is itself XML, it must be XML-escaped when placed inside the `<Coefficients>` element of the SOAP body (`&lt;block&gt;...`). That is exactly why the speaker reports it back escaped-inside-escaped in the LastChange event, which matches the double-unescape your tuning.rs already does.

### 3.4 Persistence
The daemon writes the accepted calibration to `/jffs/sonarEQ.xml` as the text of
a `<coefficients>` element, inside `<calibration calibration_id=...>` with a
`<configuration>`, under a `<sonar>` root. It stores multiple calibrations and
picks one by matching the current configuration (bonded sub, surrounds, etc.) at
apply time ("Matching config %s found in sonarEQ.xml, applying coeffs";
"No matching config found ... blanking coeffs"). An empty Coefficients string
erases the file. Bonding or unbonding a sub/satellite clears the Sonar config.

### 3.5 Sample rate
Design the biquads for the internal rate. Sonos's internal DSP runs at 44100 Hz
(community-sourced, consistent across sources; treat as highly likely). Use
fs = 44100 unless a live readback says otherwise.

---

## 4. How to apply it yourself

You already have two of the three pieces: a room measurement
(`sonostune measure`) and the write path (`SetRoomCalibrationX`, via
`restore_room_calibration`). The missing piece was the encoder, which is now
known. The pipeline:

### 4.1 Recipe
1. SAVE FIRST. Read and store the speaker's current Sonar state (`sonostune tuning save`) so you can always put it back. Non-negotiable; a bad filter can sound awful (it is reversible, but save anyway).
2. MEASURE the room with sonostune (you already compute band levels / a curve).
3. DESIGN a correction. Pick a target curve (flat, or a gentle house curve: slight bass lift, slight treble roll-off). Compute the correction = target / measured, smoothed (less smoothing low, more high), with sane boost/cut limits (e.g. +/-6 to +/-9 dB). Fit it to <=16 peaking/shelf biquads per channel (RBJ cookbook, or a least-squares fit, same idea as REW auto-EQ). Keep every biquad stable (poles inside the unit circle).
4. ENCODE each biquad as `custom,<b0>,<b1>,<b2>,<a1>,<a2>` with 8-hex-digit big-endian float32 values; assemble the `<block>` document (section 3.3).
5. WRITE it: `SetRoomCalibrationX(InstanceID=0, CalibrationID=<your id>, Coefficients=<the escaped block doc>, CalibrationMode="spectral")`.
6. ENABLE: `SetRoomCalibrationStatus(InstanceID=0, RoomCalibrationEnabled=1)`.
7. VERIFY: re-measure with Trueplay on vs off (sonostune already does this) and confirm the curve moved the way you intended. If it sounds wrong, write back the saved tuning (or an empty Coefficients to clear) and toggle off.

### 4.2 Reference encoder (Python, confirmed working)
In this folder: `docs/sonar_codec.py` decodes the shipped default and
encodes an arbitrary biquad. Core:

```python
import struct, math
def f32_hex(x):                      # float -> 8 hex digits, big-endian
    return struct.pack(">f", x).hex()
def peaking(f0, gain_db, Q, fs=44100):   # RBJ peaking EQ, returns b0,b1,b2,a1,a2 (a0=1)
    A=10**(gain_db/40); w0=2*math.pi*f0/fs; al=math.sin(w0)/(2*Q); cw=math.cos(w0)
    b0,b1,b2 = 1+al*A, -2*cw, 1-al*A
    a0,a1,a2 = 1+al/A, -2*cw, 1-al/A
    return [b0/a0, b1/a0, b2/a0, a1/a0, a2/a0]
def custom_value(bq):                # one <param> value for a custom biquad
    return "custom," + ",".join(f32_hex(v) for v in bq)
```

### 4.3 Rust sketch (fits your architecture)
Encoding belongs in the domain layer (pure, testable); the write already exists
in `adapters/upnp/calibration.rs`.

```rust
/// One biquad as the speaker's `custom` filter value: 5 big-endian f32 as 8 hex digits.
fn custom_value(b: [f32; 5]) -> String {
    let hex = |x: f32| {
        let bytes = x.to_be_bytes();
        format!("{:02x}{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2], bytes[3])
    };
    format!("custom,{},{},{},{},{}", hex(b[0]), hex(b[1]), hex(b[2]), hex(b[3]), hex(b[4]))
}

/// The Coefficients block document for one or two channels of biquad cascades.
/// `sets[ch]` is that channel's list of biquads [b0,b1,b2,a1,a2].
fn coefficients_doc(block_id: &str, sets: &[Vec<[f32; 5]>]) -> String {
    let mut p = String::new();
    for (ch, biquads) in sets.iter().enumerate() {
        p.push_str(&format!("<chan_{ch}_set><section>"));
        for (i, bq) in biquads.iter().enumerate() {
            p.push_str(&format!("<param name=\"filter_{ch}_{i}\" value=\"{}\"/>", custom_value(*bq)));
        }
        p.push_str(&format!("</section></chan_{ch}_set>"));
    }
    format!("<block><id>{block_id}</id><mode>Active</mode><parameter>{p}</parameter></block>")
}
// Then XML-escape the whole doc into the <Coefficients> argument of SetRoomCalibrationX,
// with CalibrationMode = "spectral". restore_args() already escapes raw values the same way.
```

Add a round-trip test against a captured block when you have one, and a domain
test that every biquad you emit is stable (|poles| < 1) and bounded in dB.

### 4.4 The two things to confirm on a real (modern) speaker, mic-free
Everything above is confirmed from 2017 v7.1 firmware and the device UI. The
UPnP contract (`Coefficients` = string) is unchanged through at least v11, but
confirm these once against your own box, which needs NO iPhone:
1. The exact `<set>`/`<section>` element names and the block `<id>` Trueplay uses, and whether the current firmware still accepts the plain `<block>` form. Read the live DSP tree and, ideally, one real Trueplay block, then match it byte for byte.
2. That your encoded biquads apply as intended (re-measure).

How to read it live (local, no cloud, no iPhone): the speaker exposes `/getDSP`
and `/putDSP` (and `/sonarctl`). These live under the device's locked htdocs and
may require the right host/headers; if `/getDSP` is gated on your firmware, the
clean fallback is exactly your issue 52/58 plan: tune once with any supported
iPhone (an old SE works, borrow one), let sonostune capture the real
`RoomCalibrationCoefficients` from the LastChange event, and diff it against the
grammar above. One capture nails items 1 and 2 permanently. The analyzer in
`docs/decode_coeff.py` is now Sonar-aware: give it a captured blob and it
pulls the hex floats, groups them into biquads, and evaluates the response curve
to confirm the layout.

---

## 5. Confidence and provenance

CONFIRMED (firmware binary + the device's own DSP UI source):
- Coefficients is a putDSP `<block>` document of `custom` biquads; not base64.
- custom value = `custom,` + 5 x IEEE-754 float32 as 8 hex digits, big-endian, comma separated; a1,a2 are standard TF denominator coefficients (identity default proves it).
- CalibrationMode in {spectral, spatial}; spatial = HT only.
- Stored at /jffs/sonarEQ.xml, matched by configuration; empty string erases.
- Internal name Sonar; endpoints /getDSP, /putDSP, /sonarctl; test tone x-rincon-sonarcal:testtone.flac; cloud sonar.ws.sonos.com for id/data upload.

CONFIRMED (Sonos blog + patents):
- iPhone-only due to per-model mic calibration curves; periodic chirp; ~45 s; PSD spatial averaging; per-product target; FIR fit to a (up to) 16-section minimum-phase biquad PE; filter computed on the phone and pushed to the speaker.

INFERRED / confirm with one live getDSP or one capture:
- Exact set/section element names and block id on current firmware; a1/a2 handling on current firmware (identity-default logic is strong but from 2017); 44100 Hz internal rate (very likely, not officially stated).

PROVENANCE of the firmware teardown:
- Image pulled from Sonos's own CDN (update-firmware.sonos.com). 2021 S1 v11.2.13 payloads are encrypted (entropy ~8.0, matches public NCC/Synacktiv research). 2017 v7.1 build 34.16-37101 PowerPC models are plaintext; big-endian squashfs extracted cleanly. The daemon is `anacapad` (PowerPC ELF). Key files: `opt/bin/anacapad`, `opt/htdocs_locked/configDSP.js`, `opt/htdocs/xml/RenderingControl1.xml`.

### Sources
- Sonos engineering blog, Trueplay spectral correction: https://tech-blog.sonos.com/posts/trueplay-spectral-correction/
- US9860670 (biquad / per-driver): https://patents.google.com/patent/US9860670
- US11877139 (impulse responses or biquad coefficients): https://patents.google.com/patent/US11877139
- US9864574 (representative spectral characteristics; coefficient tuples): https://patents.google.com/patent/US9864574
- svrooij RenderingControl docs: https://sonos.svrooij.io/services/rendering-control
- SoCo UPnP wiki: https://github.com/SoCo/SoCo/wiki/Sonos-UPnP-Services-and-Functions
- Device firmware (configDSP.js, anacapad, RenderingControl1.xml): Sonos v7.1 build 34.16-37101, extracted locally.

---

## 6. Legal / safety note
This is interoperability reverse engineering of a device you own, to make your
own tool work: understanding a data format, not circumventing copy protection or
redistributing Sonos software. Writing your own filters to your own speaker is
your call. Risks: a bad filter sounds bad (reversible), and if Sonos changes the
format in a future firmware your blob could be rejected or ignored (the UPnP
contract has been stable for years, but it is theirs to change). Always keep the
saved original tuning and restore it on every exit, which your measure.rs
discipline already does for other settings.
