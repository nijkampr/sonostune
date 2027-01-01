# Trueplay ("Sonar") research notes

These are notes, not a spec. Nothing here is something sonostune does.

**Status.** The storage format below comes from 2017 firmware (version 7.1). It is not confirmed on current firmware, and the first measurements on current firmware point the other way. Between 13 and 15 December 2026 we read an Arc Ultra, a Sub 4 and two Era 300 speakers, all on firmware 98.1. This is one Quick Tune (Trueplay measured with the speaker's own microphones, started from the Sonos app), one run, on this one set of speakers, so it shows what happened there and not what happens everywhere:

- None of the four lists `SetRoomCalibrationX` in its RenderingControl description. Only `GetRoomCalibrationStatus` and `SetRoomCalibrationStatus` are there.
- During one real Quick Tune (14 December), the notices from the speaker held only "available" and "on". No calibration ID, no coefficients, no mode.
- `GET /getDSP` answered HTTP 500 on many tries on 15 December, always 500. We do not know why. A made-up page answers 404, so the page seems to exist.
- A run with an iPhone (Advanced Tuning: you walk around the room waving the phone, which records) has not been recorded yet.

So treat everything under "Seen in 2017 firmware" as history. Follow-up work, including the iPhone run, is tracked in issue #271. The names found in the iPhone app are in `docs/trueplay-phone-app.md`, and the plan for finding out where data goes during a tune is in `docs/trueplay-capture-plan.md`.

Where this comes from: the 2017 firmware was read for interoperability, to understand a data format. The other sources are listed at the end.

## Words used here

- **Biquad:** a small filter with two feedback terms and three feed-forward terms. A stack of them makes an equaliser (EQ).
- **Coefficients:** the five numbers that define one biquad, called b0, b1, b2, a1 and a2.
- **FIR filter:** a filter described by a long list of values, one per sample. It is accurate but costly to run, so Sonos fits it with biquads instead.
- **Float32:** a number stored in 4 bytes, as 8 hex digits in text.
- **Big-endian:** the most significant byte comes first. `3f800000` is 1.0 read this way.
- **Notice:** a message the speaker sends on its own when something changes. sonostune reads these for the values it needs.
- **Firmware:** the software that runs inside the speaker.
- **Quick Tune:** Trueplay measured with the speaker's own microphones, started from the Sonos app. Sonos's support pages list it for Android, for some speakers.
- **Advanced Tuning:** Trueplay measured by walking around the room waving an iPhone. iPhone only.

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
- **`GET /getDSP` answered 500 every time** on many read tries on 15 December: different methods, empty and filled bodies, a few made-up query parameters. The 2017 way to read the filter tree did not work here. We do not know the reason, and we do not know whether anything would make it answer. A made-up page answers 404, so the page seems to exist.
- **Do not try the pages `/getDSP` and `/putDSP` on a speaker.** `/putDSP` can change it.
- **Bonded speakers refuse a notice subscription** with HTTP 503 but still answer `GetRoomCalibrationStatus`.
- **The four on and available values.** Of the four seen flipping during the one Quick Tune on 14 December (`SonarEnabled`, `SonarCalibrationAvailable`, `RoomCalibrationEnabled`, `RoomCalibrationAvailable`), two came from status answers and not from notices. It is a small check, so we say only that no coefficients showed up in either way.

## The newer local connection (port 1443)

Read only, 15 December 2026, mostly on the Arc Ultra. The speaker's discovery page (`/info`) names a second local connection, on port 1443, over TLS, with a web and a websocket address. It wants an API key in a header. The key it accepted is a publicly known one, found in the community project jjlawren/sonos-websocket. It is not printed here.

- **`homeTheater/options`** answered on the Arc Ultra with these fields: `nightMode`, `enhanceDialog`, `enhanceDialogLevel`, `groupingLatency`, `enableTrueRoom` and `enableVirtualHeight`. On that Arc, `enableTrueRoom` was false while `RoomCalibrationEnabled` was 1 (and available). So `enableTrueRoom` is not simply the newer name for `RoomCalibrationEnabled`. What it switches is not known.
- **Calibration-like names under the player** (`roomCalibration`, `calibration`, `trueplay`, `trueroom`, `tuning`) answered 404.
- **The Sub and the Era 300 speakers** answered `ERROR_UNSUPPORTED_NAMESPACE` for `homeTheater/options`.
- **`trueplay/status`** (a GET, with the same public key in the header `X-Sonos-Api-Key`) answered 200 on every speaker tried, bonded ones too (firmware 98.1: an Arc Ultra, a Sub 4, two Era 300; and on an Arc, a Sub Mini and two Era 100 SL, found by @wildheathen in #271). It looks like `{"_objectType":"trueplayStatus","orientation":"HORIZONTAL","sonarState":"ENABLED_AVAILABLE"}`. `sonarState` was `ENABLED_AVAILABLE` (tuned, on), `DISABLED_AVAILABLE` (tuned, off) or `DISABLED_UNAVAILABLE` (no tuning it can use). That last one is not proof that a speaker has none: on the second set, the Arc had accepted a tuning and stayed on `DISABLED_UNAVAILABLE` until all four speakers had a tuning. That is one set. The speaker's certificate is not one a computer trusts.
- **What sonostune sends.** Stats for nerds (`check --nerds`) makes this one GET, per speaker of the room, and reads only `sonarState`. The path is fixed in the code, and there is no general client for this port. `trueplay/discovery` and `trueplay/presenceDiscovery` are never called, because they may make a sound. Accepting the speaker's certificate is limited to that one call, to an address on the home network. Nothing secret goes along, and the answer only sets a status word. Everything else here is still never sent, and sonostune changes nothing on this port.
- **Warning.** This connection can also change settings. sonostune changes nothing there, and these notes do not explain how. Do not try changes on a speaker.

## Still open

- How the Sonos app sends a tuning on current firmware, and whether anything goes between phone and speaker at all. The best lead is the `sonos_coreaudio_trueplay_v1` message names in the iPhone app (see `docs/trueplay-phone-app.md`). The port 1443 connection showed no calibration resource. The plan to look at where data goes, without reading contents, is `docs/trueplay-capture-plan.md`.
- Whether current firmware uses the same Coefficients layout at all, or the same block and element names.
- The sign of a1 and a2 (see above).
- The internal sample rate. 44100 Hz is the figure community sources give for Sonos DSP. It is not confirmed.
- What Advanced Tuning with an iPhone sends. A recording of one run would settle several of these. Tracked in #271, which also covers the iPhone run.
- Whether the speaker sends the coefficients at some other moment, such as the first notice after a restart.

## How Trueplay works (from Sonos's own description)

- **iPhone only for Advanced Tuning.** Sonos says it measured every iOS model's microphone and has a correction curve for it. Android microphones vary too much. Quick Tune uses the speaker's own microphones instead.
- **The measurement.** The speaker plays a repeating chirp from a file it serves itself, for about 45 seconds. The phone records many positions, averages them, and compares the result to a target curve for that product.
- **The fit.** The correction is computed on the phone as an FIR filter, then fitted with about 16 biquads (the blog's number) and, says Sonos, sent to the speaker. Amplitude only, no phase.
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
- Community notes on the speaker's internals:
  - BookCatKid/anacapad-internals (https://github.com/BookCatKid/anacapad-internals): notes on the speaker's audio program, one firmware generation older than 98.x. It lists `RoomDetectionStartChirping` (inputs `Channel`, `DurationMilliseconds`, `ChirpIfPlayingSwappableAudio`, output `PlayId`) and describes it as finding out which speaker is which while arranging surrounds. We do not claim it is Quick Tune.
  - hermes-gadget/Moggie (https://github.com/hermes-gadget/Moggie): reads `/getDSP` on old firmware. Its own notes say `/getDSP` answered 500 in its earlier recon, so it is no proof the page works on newer firmware.
  - jjlawren/sonos-websocket (https://github.com/jjlawren/sonos-websocket): a client for the port 1443 connection, source of the public key.
- Security research that opened Sonos speakers (hardware and firmware, not this feature):
  - Synacktiv, Sonos One: https://synacktiv.com/publications/dumping-the-sonos-one-smart-speaker
  - NCC Group, Black Hat USA 2024: https://nccgroup.com/media/uzbp3ttw/bhus24_sonos_whitepaper.pdf
  - ret2, Pwn2Own 2024: https://blog.ret2.io/2025/06/11/pwn2own-soho-2024-sonos-exploit/
  - trulyspinach/sonos-fenway: https://github.com/trulyspinach/sonos-fenway
- svrooij RenderingControl docs: https://sonos.svrooij.io/services/rendering-control
- SoCo UPnP wiki: https://github.com/SoCo/SoCo/wiki/Sonos-UPnP-Services-and-Functions
- 2017 firmware v7.1 (build 34.16-37101), read for interoperability: the device DSP page script and the audio daemon's strings.
