# Trueplay ("Sonar") research notes

These are notes, not a spec. Nothing here is something sonostune does.

**Status.** The storage format below comes from 2017 firmware (version 7.1). It is not confirmed on current firmware, and the first measurements on current firmware point the other way. Between 13 and 15 December 2026 we read an Arc Ultra, a Sub 4 and two Era 300 speakers, all on firmware 98.1. This is one Quick Tune, one run, on this one set of speakers, so it shows what happened there and not what happens everywhere:

- None of the four lists `SetRoomCalibrationX` in its RenderingControl description. Only `GetRoomCalibrationStatus` and `SetRoomCalibrationStatus` are there.
- During one real Quick Tune (14 December), the notices from the speaker held only "available" and "on". No calibration ID, no coefficients, no mode.
- `GET /getDSP`, tried once on 15 December, answered HTTP 500. A made-up page answers 404, so the page may be there but give nothing. One try proves little.
- A run with an iPhone (Advanced Tuning) has not been recorded yet.

So treat everything under "Seen in 2017 firmware" as history. Follow-up work, including the iPhone run, is tracked in issue #271.

Where this comes from: the 2017 firmware was read for interoperability, to understand a data format. The other sources are listed at the end.

## Words used here

- **Biquad:** a small filter with two feedback terms and three feed-forward terms. A stack of them makes an equaliser (EQ).
- **Coefficients:** the five numbers that define one biquad, called b0, b1, b2, a1 and a2.
- **FIR filter:** a filter described by a long list of values, one per sample. It is accurate but costly to run, so Sonos fits it with biquads instead.
- **Float32:** a number stored in 4 bytes, as 8 hex digits in text.
- **Big-endian:** the most significant byte comes first. `3f800000` is 1.0 read this way.
- **Notice:** a message the speaker sends on its own when something changes. sonostune reads these for the values it needs.
- **Firmware:** the software that runs inside the speaker.

## Seen in 2017 firmware

Source: the plain (unencrypted) 2017 v7.1 firmware, and the device's own DSP web page script. These points were read from the program's text and code in one teardown, and nobody has checked them again. Not re-checked on anything newer.

- **Name.** Sonos calls the room correction subsystem "Sonar". The firmware has the endpoints `/getDSP`, `/putDSP` and `/sonarctl`, the test tone `x-rincon-sonarcal:testtone.flac`, and a web address `sonar.ws.sonos.com` for uploading data and IDs.
- **The call.** `SetRoomCalibrationX(InstanceID, CalibrationID, Coefficients, CalibrationMode)` writes a tuning. There is no matching read call, which is why sonostune reads the three values from the speaker's change notices. The event names are `RoomCalibrationID`, `RoomCalibrationCoefficients` and `RoomCalibrationCalibrationMode`.
- **Mode.** The handler accepts `spectral` and `spatial` and rejects anything else. Spectral is the frequency correction. Spatial is timing correction, for soundbars and home theatre only.
- **The Coefficients text.** Not base64 and not a bare list of numbers. It is a small XML document passed to the same parser as the `/putDSP` debug endpoint, under 10000 bytes. The layout, from the device's DSP page script:

```xml
<block>
  <id>BlockId</id>
  <mode>Active</mode>
  <parameter>
    <chan_0_set>
      <section>
        <param name="filter_0_0" value="custom,3f800000,bfe66666,3f4f5c29,bfe66666,3f4f5c29"/>
      </section>
    </chan_0_set>
  </parameter>
</block>
```

  A `custom` filter is one biquad: five float32 values as 8 hex digits each, big-endian, in the order b0, b1, b2, a1, a2. The firmware has other filter types too (high pass, low pass, shelves and so on); Trueplay is only known to use `custom`. Sonos's blog describes about sixteen filters; whether that is per channel is not known.
- **Reading the default.** The default value above decodes to b = 1, -1.8, 0.81 and a = 1, -1.8, 0.81. Numerator and denominator are equal, so it is a flat filter that changes nothing. That fits reading a1 and a2 with their usual sign, and `docs/sonar_codec.py` does. It is **likely, not proven**: one default value cannot rule out that the firmware flips the sign internally.
- **Storage.** The speaker keeps accepted tunings in `/jffs/sonarEQ.xml`, picked by matching the room set-up (sub, surrounds). Bonding or unbonding clears them. An empty Coefficients text erases them.

## Measured on firmware 98.1

Read only, on 13, 14 and 15 December 2026. Arc Ultra, Sub 4 and two Era 300 speakers.

- **`SetRoomCalibrationX` is not listed** in `/xml/RenderingControl1.xml` on any of the four. The variables `RoomCalibrationID`, `RoomCalibrationCoefficients` and `RoomCalibrationCalibrationMode` are still listed. The call may be gone or only hidden. This was not tried, because it would change the speaker. It contradicts the idea that the 2017 write path still works.
- **Notices carry no coefficients.** The first notice from the Arc Ultra has only `SonarEnabled` and `SonarCalibrationAvailable`. During a real Quick Tune the notices held only "available" and "on". A tuning saved with `sonostune tuning save` therefore holds no ID, no coefficients and no mode.
- **`GET /getDSP` answered 500** on one try. The 2017 way to read the filter tree did not work here, and a made-up page answers 404, so the page may exist but give nothing.
- **Do not try these pages on a speaker.** `/putDSP` can change it.
- **Bonded speakers refuse a notice subscription** with HTTP 503 but still answer `GetRoomCalibrationStatus`.
## Still open

- How the Sonos app writes a tuning on current firmware. The newer local connection (port 1443) has now been looked at, on one Arc Ultra: it opens with the public key `123e4567-e89b-12d3-a456-426655440000`, and its `homeTheater/options` exposes `enableTrueRoom` and `enableVirtualHeight`, but no calibration or coefficient resource turned up at the REST layer. The write path and the self-tune trigger are still unseen; they are a websocket command or a capture away. See `docs/trueplay-capture-runbook.md`.
- Whether current firmware uses the same Coefficients layout at all, or the same block and element names.
- The sign of a1 and a2 (see above).
- The internal sample rate. 44100 Hz is the figure community sources give for Sonos DSP. It is not confirmed.
- What Advanced Tuning with an iPhone sends. A recording of one run would settle several of these. Tracked in #271, which also covers the iPhone run.
- Whether the speaker sends the coefficients at some other moment, such as the first notice after a restart.

## How Trueplay works (from Sonos's own description)

- **iPhone only for Advanced Tuning.** Sonos measures every iOS model's microphone and ships a correction curve for it in the app. Android microphones vary too much. Quick Tune uses the speaker's own microphones instead.
- **The measurement.** The speaker plays a repeating chirp from a file it serves itself, for about 45 seconds. The phone records many positions, averages them, and compares the result to a target curve for that product.
- **The fit.** The correction is computed on the phone as an FIR filter, then fitted with about 16 biquads (the blog's number) and sent to the speaker. Amplitude only, no phase.
- The patent US9860670 says calibration data may include the coefficients of a biquad filter, and that filters may be applied per audio driver. US11877139 says the room response may be represented as impulse responses or biquad coefficients.

## Do not write a made-up tuning to a speaker

Nothing here is a recipe, and it should not be turned into one. A tuning written to a speaker is untested on current firmware. The format is unconfirmed, `SetRoomCalibrationX` may not exist on it, and a bad tuning could leave a room sounding wrong with only the Sonos app to fix it. There is also no safe way back: a saved tuning holds no coefficients on firmware 98.1, so there may be nothing to put back.

**What sonostune does.** `src/adapters/upnp/calibration.rs` reads the room calibration status (on or off, available or not) and the model and software version. It also has `restore_room_calibration`, which sends the three saved values (ID, coefficients, mode) of a saved tuning back unchanged, and refuses a tuning that lacks any of them. Nothing in the command line or the window calls it. Only tests reach it, against a fake speaker. sonostune builds, encodes and writes no tuning of its own.

## Files

- [`sonar_codec.py`](sonar_codec.py): decodes the 2017 default value and encodes one biquad in the same text form, to check the maths. It prints text only and never contacts a speaker. For study only: do not send its output to a speaker. Run it with `python3 -I docs/sonar_codec.py`.

## Sources

- Sonos engineering blog, Trueplay spectral correction: https://tech-blog.sonos.com/posts/trueplay-spectral-correction/
- US9860670 (biquad coefficients, filters per driver): https://patents.google.com/patent/US9860670
- US11877139 (response as impulse responses or biquad coefficients; nothing per driver): https://patents.google.com/patent/US11877139
- US9864574 (calibration from representative spectral characteristics; mentions filter coefficients only in general, no biquads): https://patents.google.com/patent/US9864574
- svrooij RenderingControl docs: https://sonos.svrooij.io/services/rendering-control
- SoCo UPnP wiki: https://github.com/SoCo/SoCo/wiki/Sonos-UPnP-Services-and-Functions
- 2017 firmware v7.1 (build 34.16-37101), read for interoperability: the device DSP page script and the audio daemon's strings.
