# Sonos Trueplay / Trueroom: iOS app teardown (the phone side)

Status: the phone-side pipeline is now confirmed from the Sonos iOS app's own
symbol surface, not just inferred from the blog and the patents. This is the
companion to `docs/trueplay-reverse-engineering.md`, which covers the mechanism,
the on-speaker storage format, and the recipe. Read that one first. This one
says what the app itself shows, where the ceiling of static analysis is, and
what you would gain by going past it.

Internal names: the older subsystem is Sonar / Trueplay. The current generation
in the shipping app is called Trueroom. Same idea, newer code.

---

## 1. The answer in five lines

1. The iOS app (version 92.01.00) is a Flutter app. The user interface is Dart. The room-correction core underneath is native C++ and Swift, and that core is what matters.
2. Apple FairPlay encrypts the app's compiled code, but not the symbol tables and reflection metadata. Plain `strings` on the encrypted main binary still prints the whole room-correction vocabulary: 313 distinct symbols that name every stage of the pipeline.
3. The pipeline those symbols describe: play a chirp, record while you wave the phone, build a bank of room impulse responses, estimate the room's acoustics (early decay time, reverberation time, direct-to-reverberant ratio), then solve for a correction with matrix math on Apple's Accelerate library, gated by a battery of per-capture quality metrics.
4. The per-iPhone-model microphone curves are not shipped as files in the app. They are either inside the encrypted binary or fetched from Sonos at runtime. The microphone is still the moat.
5. The result becomes the biquad block from the companion doc, stored on the speaker. Phone computes, speaker stores. The two halves now meet.

---

## 2. Method and scope

This is static analysis of the app bundle: unzip, then `otool`, `strings` and
`plutil` over the files. Nothing from the app was executed. No copy protection
was removed or circumvented. The app is one the owner installed and owns.
Nothing was uploaded; the extracted text stays on the owner's machine.

What FairPlay does and does not hide, and why `strings` still works:

- FairPlay encrypts only the executable code pages (the `__TEXT` segment flagged by `LC_ENCRYPTION_INFO` with `cryptid 1`).
- It does not encrypt the Mach-O symbol table, the Swift and Objective-C type metadata, or the C++ mangled names the linker left in place.
- So the names of every class, method and type survive in the clear, even though the code that implements them does not. You get the blueprint, not the wiring.

---

## 3. What the app is

- Bundle id `com.sonos.SonosController2`, version 92.01.00, arm64, built against iOS 18.
- A Flutter app: the top-level user interface and flow live in `App.framework` as a compiled Dart snapshot. `Flutter.framework`, `rive_native` and `RiveRuntime` are the rendering and animation engines.
- The room-correction code is not Dart. It is a native C++ namespace (`sonos::spatial`) plus Swift, calling Apple's Accelerate (vDSP and BLAS) and CoreMotion. This is the part worth reading.

---

## 4. Encryption status

Every executable in the bundle, by cryptid (1 means FairPlay encrypted, 0 means readable):

| Binary | cryptid | Note |
| --- | --- | --- |
| Sonos (main) | 1 | encrypted, but its metadata and symbols are readable |
| App.framework | 1 | the Dart app snapshot, encrypted |
| Flutter.framework | 1 | engine |
| rive_native, RiveRuntime | 1 | animation engines |
| SonosWidgetExtension.appex | 1 | no clear-text extension to help us |
| BrazeKit, Sentry, LoginWithAmazon, FlutterPluginRegistrant | 0 | third-party SDKs, no Trueplay content |

There is no binary in the bundle whose code pages can be read without decrypting
it. The findings below come entirely from the readable metadata.

---

## 5. The pipeline, confirmed from the app's own symbols

### 5.1 Signal and capture
User interface flow symbols: `SpatialTuneWizard`, `SpatialTuneSubwiz`,
`TestSpatialTunePage`, `SpatialTuneTestTonesPage`, `shouldAttemptSpatialTune`.
So the advanced tune plays test tones (the chirp the companion doc describes)
and reads phone motion. The `SonarState` enum carries an `Orientation`, which is
the phone's attitude from CoreMotion while you wave it. This confirms section
2.2 of the companion doc from the app side: test tone plus motion-gated capture.

### 5.2 Room acoustics estimation
The native core is a C++ namespace `sonos::spatial` built around a bank of room
impulse responses:

- `RIRBank`: the collected room impulse responses, one per captured position.
- `EnergyDecayCurve`: the energy decay of each response over time.
- `estimate_edt`, `estimate_t60`, `estimate_drr`, `estimate_features`: it estimates early decay time (EDT), reverberation time (T60) and the direct-to-reverberant ratio (DRR).
- Types `EDTParams`, `T60Params`, `DRRParams`, `EstimatorConfig`, `EstimatedParams`, `EstimatorOutput`.

This is standard room-acoustics measurement. The app is not just taking an
average spectrum; it characterises how the room decays and how much of the sound
is direct versus reflected, then corrects with that in hand. This is why the
phone has to move: one static spectrum cannot give you a decay curve or a
direct-to-reverberant ratio.

### 5.3 Per-capture quality gating
Swift metrics computed per chirp period decide whether a capture is usable:
`SpectralSimilarity`, `leadingEdgeSpectralSimilarity`, `correlationMaxValue`,
`thresholdPeak`, `priorEnergy`, `posteriorEnergy`, `Coherence`, `noiseRms`,
`signalRms`, `snr`, `normalisedResiduals`, `peakMagnitudeRatios`,
`decayConstant`, `Kurtosis`, `RiseTime`. These are how the app knows a capture
was clean enough, whether you were moving, and whether the room was too noisy.
This is the "keep waving" and "too loud in here" logic.

### 5.4 The solve
`trueplayBLASMatrixMultiply`, specialised for `complex<double>` and for `float`,
runs the frequency-domain linear algebra on Apple's Accelerate BLAS. The
correction is solved as matrix math over the measured responses, not assembled
by hand. Telemetry symbols (`packTrueplayTelemetryData`,
`endAppTrueplayReportTelemetry`, `telemetry_put_extractor_output`) show the
measured features are also packed up for Sonos, which matches the data-upload
service named in the companion doc.

### 5.5 The flow
`SpatialTuneWizard` runs the test tones, you wave (`Orientation`), then
`initQuickTuneAfterSpatialTune` hands off to QuickTune, which uses the speaker's
own microphones. So the advanced (phone-mic) tune and the quick (speaker-mic)
tune are stages of one flow, with the phone tune first and the speaker-mic step
after.

### 5.6 Trueroom, the current generation
The shipping app's calibration API is named Trueroom, not Trueplay:
`enableTrueRoom`, `isTrueRoomConfigured`, `isTrueRoomEnabled`, `canUseTrueRoom`,
`trueRoomCalibrationState`, `TrueroomEstimator`, `generateCalibrationID`,
`getCalibrations`, `getLastCalibration`, `removeAllCalibrations`,
`getCalibrationStatus(timeout, authorization, corrId, allowLegacyCerts)`,
`sonosTrueroomSetupProtocol`, `TrueroomMicProtocol`, `micMetrics`,
`AccessoryTrueRoomCalibrationState`, `productTrueRoomDenyList`.

The `authorization`, `corrId` and `allowLegacyCerts` arguments say the modern
calibration talks to a Sonos cloud service over an authenticated, certificate-pinned
connection. The old plain endpoints from the firmware (`x-rincon-sonarcal`,
`testtone`, `sonar.ws.sonos.com`) did not appear in the app's clear text at all.
The transport has moved; the stored result on the speaker is still the biquad
block.

---

## 6. The microphone moat, confirmed from absence

The name hunt for per-model microphone calibration curves found only user
interface assets: `advanced_tuning.riv`, `spatial_tuning.riv` and a few tuning
images. No data file on disk holds microphone curves. So the per-iPhone-model
calibration lives inside the encrypted binary or is fetched from Sonos at
runtime. Either way Sonos does not ship it as a readable asset. This is the
clearest confirmation yet of why the feature is iPhone only: the one piece that
makes a phone mic trustworthy is the one piece they keep locked up.

---

## 7. End to end: the phone side meets the speaker side

Putting this doc together with the companion:

Phone: play chirp, record while moving (CoreMotion), build a bank of room
impulse responses, estimate EDT, T60, DRR and the energy decay curve, solve a
correction with Accelerate BLAS against a per-product target curve, produce a
set of filter coefficients, gated throughout by the quality metrics.

Speaker: receive the coefficients, store them as a putDSP block of `custom`
biquads in `/jffs/sonarEQ.xml`, apply them (the `anacapad` daemon).

The companion doc solved the speaker side from firmware. This doc solves the
phone side from the app. They join at the coefficients.

---

## 8. The ceiling, and what is past it

What static analysis gives: the full architecture, every stage, every type name,
the libraries used, the cloud-flow shape. What it cannot give: the actual
implementation code (encrypted), the exact target curves, and the per-model
microphone curves (encrypted or server-side).

Three ways to go deeper, highest effort last, with what each buys:

1. Read the speaker, not the phone. The speaker will hand you the finished
   coefficient block over UPnP after a real tune, which is the ground-truth
   output. sonostune already has the read path. This needs no decryption and no
   iPhone beyond borrowing one for a single tune. For the goal of applying this
   yourself, this is the high-value, low-effort move, and it is already in the
   companion doc's section 4.4. Nothing below beats it for practical payoff.
2. Capture a live tune. Run an advanced tune with the phone behind a proxy and
   record the traffic. This would reveal the real cloud calibration payloads and,
   if the microphone curves are server-side, the curves themselves. The cost is
   the certificate pinning the Trueroom symbols imply: a plain proxy is refused,
   so this needs an instrumented device to get past the pinning, the same wall
   as path 3 below: without a jailbroken or otherwise instrumented device you do
   not get past it. It yields real data, not code.
3. Decrypt the binary. The code pages are only encrypted on disk, so in
   principle an owner can obtain a decrypted image from a device they own and
   run it through a decompiler, and the native C++ (the `sonos::spatial`
   estimators, the BLAS solve) and the Swift decompile cleanly once decrypted.
   In practice this needs a jailbroken device. The offline decryptors that
   derive the page keys from the IPA's own SINF and SUPF records still need the
   account's 16-byte FairPlay credential, and that credential can only be pulled
   from a jailbroken device that has an App Store app from the same Apple ID
   installed. No jailbreak, no credential, no decryption. Two further caveats:
   the Flutter and Dart layer stays painful to decompile even decrypted, and
   this is a heavier, legally greyer path than the two above. It is the only
   route to the exact algorithm, but for replicating the method you do not need
   the exact algorithm.

So: this app, as a file on disk, is read out. Going deeper means a decrypted
dump or a live capture, both of which need a jailbroken or instrumented device
and real effort, and neither of which is required to build the feature in
sonostune.

### The borrowed-iPhone play (no jailbreak, no decryption)

This is the route that fits a borrowed phone, and it is the one worth doing. You
do not touch the app binary and you do not touch the cloud traffic. You let the
tune run and read what it leaves on the speaker.

1. Put the borrowed iPhone, the speaker, and the machine running sonostune on the same network.
2. Start sonostune's tuning watch (the listen-while-Trueplay-runs path), then run an Advanced Tune (the wave) from the Sonos app on the borrowed phone, start to finish.
3. sonostune listens to the RenderingControl LastChange event while the tune runs and captures the real RoomCalibrationCoefficients the app pushes, with GetRoomCalibrationStatus for the enabled and calibration-id state. Whatever transport the modern app used, local or cloud, the result lands on the speaker, and the speaker is not pinned against you.
4. Decode the captured block with the codec from the companion doc. That is Sonos's own ground-truth output for your room: the exact biquad cascade in the exact wire format.

This closes both open items from the companion doc's section 4.4 in a single
capture: no decrypt key, no jailbreak, no proxy. Hand the phone back and keep
the block.

---

## 9. What this means for sonostune

sonostune already does the measurement half (Welch spectra, bands, the
confidence interval) and already has the read and write path for the speaker's
calibration state. The app teardown confirms the method is reproducible without
Sonos secrets:

- You estimate the room from your own measurement. You do not need Sonos's target curve; you choose your own.
- You fit a biquad cascade and write it with the encoding from the companion doc.
- The acoustics the app estimates (decay time, direct-to-reverberant ratio) are things you can also compute from an impulse response if you want to move past a single averaged spectrum. That is a direction, not a requirement.

The one thing you cannot reproduce is Sonos's per-model microphone curve, and you
do not need it: you measure with your own microphone, whose response you can
calibrate once yourself.

---

## 10. Confidence and provenance

CONFIRMED from the app's readable metadata:

- Flutter app, native C++ (`sonos::spatial`) and Swift core, Accelerate (vDSP, BLAS) and CoreMotion.
- The estimator stages: `RIRBank`, `EnergyDecayCurve`, EDT, T60, DRR.
- The per-capture quality metrics (the full list in section 5.3).
- The BLAS frequency-domain solve (`trueplayBLASMatrixMultiply`).
- The flow: `SpatialTuneWizard` plays test tones, reads `Orientation`, hands off to QuickTune.
- Trueroom is the current API name, with an authenticated, certificate-pinned cloud flow.
- No per-model microphone curve is shipped as a readable file.

NOT RECOVERABLE by static analysis (would need a decrypted dump or a live capture):

- The implementation of each estimator and the solve.
- The exact per-product target curves and per-model microphone curves.
- The exact modern cloud calibration payloads.

PROVENANCE: read-only static analysis of the Sonos iOS app bundle, version
92.01.00, that the owner installed and owns. Tools: unzip, otool, strings,
plutil. Nothing from the app was executed, no encryption was removed, and
nothing was uploaded. The extracted symbol list and string hits were kept
locally.

---

## 11. Legal and safety note

Same footing as the companion doc. This is interoperability analysis of an app
you own: reading the names the developers left in the binary to understand how a
feature works, so you can build the same kind of feature in your own tool. No
copy protection was circumvented and no Sonos code is redistributed. The three
deeper paths in section 8 are described, not performed; a decrypted dump in
particular is the owner's own call and carries its own legal weight depending on
where you are. None of it is needed to use what this doc and its companion
already establish.
