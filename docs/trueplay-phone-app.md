# Trueplay and the iPhone app: what the names in it show

These are notes, not a spec. Nothing here is something sonostune does. Read `docs/trueplay-reverse-engineering.md` first (the speaker side). The plan for finding out more is in `docs/trueplay-capture-plan.md`.

**Status.** Everything below comes from names found in the Sonos iPhone app, version 92.01.00. A name tells us that something exists. It does not tell us what it does, when it runs or whether it is used. The "Seen" parts are facts about the names. The "What we think it means" parts are guesses, each with how sure we are. Nothing in the app was run or decrypted.

## Words used here

- **Trueplay:** Sonos's room correction. The speaker plays a sound, a microphone listens, and the speaker's equaliser is adjusted to the room.
- **Quick Tune:** the version of Trueplay that uses the speaker's own microphones. Sonos's support pages list it for Android, for some speakers (https://support.sonos.com/en-us/article/trueplay-compatible-devices-and-sonos-products).
- **Advanced Tuning:** the version where you walk around the room waving an iPhone, which records. It is iPhone only.
- **Trueroom:** a second name in the app. What it covers is one of the open questions below.
- **Biquad:** a small filter with five numbers (coefficients). A stack of them makes an equaliser.
- **Coefficients:** the numbers that define a biquad.
- **Name (symbol):** a label for a function, type or file that a program keeps inside itself. We read names only, never the code behind them.
- **Protobuf:** a compact way to pack messages that programs send to each other. nanopb is a small version of it for speaker-sized chips.
- **Estimator:** a calculation that guesses a room property, such as how long a sound takes to fade.
- **Notice:** a message the speaker sends on its own when something changes.

## How it was read

On 15 December 2026, from a copy of the iPhone app (version 92.01.00). We ran the standard tools that list the names in a program file (`strings` and similar) and looked at the list of files in the app. No code from the app was run. Nothing was decrypted. The app's code is encrypted by Apple, so the names are all there is to read, and only some of them: one search for certificate pinning names was cut off after 30 lines, so it did not finish. Nothing was uploaded.

## Seen: the names

**The app.** It is a Flutter app (the screens are Dart). The room correction names come from native C++ and from Swift.

**Messages to the audio core.** Messages in a group called `sonos_coreaudio_trueplay_v1`:

- `ApplySpectralTuning`, `ApplySpatialTuning`, `ClearAllTunings`
- `GetDeviceConfig` (a request and a response)
- `encodeApplySpectralTuningRequest`, taking a string, a `TPPlayerSetupInfo` and a list of `TPChannel`
- `BiquadCoeffs_fields` (a naming style that nanopb produces)
- `AudioCoreRpcVersion`, `AudioCoreRpcBuffer`, `AudioCoreMessage`

**Fitting.** `BiquadFitter`, `BiquadFitParams`, `BiquadTargetParams`, `createSosTarget`, `trueplayBLASSolveLinearSystem`, `trueplayBLASMatrixMultiply`.

**Quality checks per capture.** Names such as `SpectralSimilarity`, `leadingEdgeSpectralSimilarity`, `correlationMaxValue`, `Coherence`, `noiseRms`, `signalRms`, `snr`, `normalisedResiduals`, `peakMagnitudeRatios`, `decayConstant`, `Kurtosis`, `RiseTime`, `thresholdPeak`, `PriorEnergy`, `PosteriorEnergy`. Some of these are parts of one longer name.

**Room estimators (`sonos::spatial`).** `RIRBank`, `EnergyDecayCurve`, `estimate_edt`, `estimate_t60`, `estimate_features`, and their settings types. `estimate_drr` is there in two pieces: the tool splits the name, but the piece with `DRRParams` is next to the others.

**Screens.** `SpatialTuneWizard`, `SpatialTuneSubwiz`, `TestSpatialTunePage`, `SpatialTuneTestTonesPage`, `shouldAttemptSpatialTune`. A `sonarState` property.

**Trueroom.** `enableTrueRoom`, `isTrueRoomEnabled`, `canUseTrueRoom`, `TrueroomEstimator`, `getCalibrations`, `getLastCalibration`, `removeAllCalibrations`, `getCalibrationStatus`. Next to the headphone names: `HeadphonesTarget` with a nested `TrueroomAPI`, `SonosAuxBoundProperty`, `AccessoryTrueroom`, `sonos_spatial_trueroom_proto`, a TrueCinema setup (`AccessoryTrueCinemaInterface`, `TrueCinemaSetupWearInstructionPage`, `TrueCinemaSetupMeasuringTryAgainPage`) and an image called `truecinema_position.png`.

**Quick Tune.** `performQuickTuneInference`, `loadQuickTuneAssetCollectionForProduct`, `quickTuneAssetsComplete`, `cancelQuicktune`, `initQuickTuneAfterSpatialTune`, `transitionSpatialToHTQuicktuneSession`.

**Settings and files.** `manualTrueplayEnabled` next to `setSelfTruePlay` and `selfTruePlay`. `SCTrueplayAssetSet` with `downloadComplete`. In the app's list of files we found screen artwork (`advanced_tuning.riv`, `spatial_tuning.riv`, a few images) and no file that looks like a microphone curve.

**Connection arguments.** `allowLegacyCerts`, `authorization` and `corrId` are arguments of almost every call in the app's control client, called `MuseV1` (settings, groups, discovery), not only the tuning ones.

**Other chirps.** `ChirpAuthentication` and `ChirpPinDetection` exist, and so does `RoomDetectionStartSignallingBody`.

## What we think it means

**The `sonos_coreaudio_trueplay_v1` messages are probably how a tuning is sent today.** Sure enough to follow up, not sure it is true. The names say "apply a spectral tuning", "apply a spatial tuning", "clear all tunings" and "get the device config", and the apply request takes a list of channels with biquad coefficients. Because nanopb names are involved, the messages are probably protobuf. We do not know how they travel: which port, whether through the speaker's local API, whether through the cloud, or whether every speaker takes them. This is a better lead than the 2017 `putDSP` XML in the reverse-engineering doc. We do not claim that XML is what the app sends now.

**`BiquadFitter` probably turns a computed correction into biquads.** Fairly sure. It matches Sonos's blog, which says a filter is fitted with about 16 biquads. Which speakers, and how many biquads, we cannot say.

**The per-capture quality names are probably the "keep waving" and "too loud here" checks.** Fairly sure about the idea, because the names are about noise, signal, similarity and timing. Not sure which name decides what.

**Trueroom is probably the headphones feature (TrueCinema), not Trueplay.** Moderately sure, and only because of the names: the Trueroom names sit next to the headphone and TrueCinema names, and there is a headphone setup flow. A reading from a speaker rules out one other idea but does not settle it. On 15 December 2026 (read only) an Arc Ultra on software 98.1 reported `RoomCalibrationEnabled` 1 while the newer local API reported `enableTrueRoom` false. So `enableTrueRoom` is not just the new name for the room correction switch. The speaker does have the field, so Trueroom is not only something inside the headphones. It is one speaker, one reading.

**The `sonos::spatial` estimators (decay time, reverberation, direct to reverberant ratio) probably belong to Trueroom.** Unsure. They may be for headphones. We have no evidence they are used for Trueplay on a speaker.

**`setSelfTruePlay` is probably the Auto Trueplay switch, not a command that starts a measurement.** Unsure. It sits beside `manualTrueplayEnabled` and is a true or false setting.

**The connection arguments say nothing about the tuning.** They are on nearly every call, so they do not show that a tune goes through a Sonos cloud service, and they do not show anything about pinning. We make no claim about pinning either way.

**The chirp names for pairing are not Trueplay.** Fairly sure. `ChirpAuthentication` and `ChirpPinDetection` read as setting up a new speaker by sound.

**No readable microphone curve in the app's files.** The curves may be downloaded when needed: `SCTrueplayAssetSet` with `downloadComplete` fits that, but it is a guess, and we have not seen what is downloaded. Sonos says it has a curve for every iPhone model. The names do not show where it is kept.

## Open question: does the app help with Quick Tune?

The Quick Tune names include an "inference" step and assets loaded per product. One reading is that the speaker does all of Quick Tune alone. Another is that the app takes part in the calculation, with downloaded files, and that results travel between phone and speaker. The names do not decide between them. Nothing was measured on the network. The one thing measured is in the reverse-engineering doc: in one recorded Quick Tune, the speaker's own notices held no coefficients. That says nothing about other channels.

## What names cannot tell

- What a function does, or whether the app ever calls it.
- Which speakers or firmware take the messages.
- Where messages go: a speaker on the local network, a Sonos server, or the audio chip inside the phone.
- What the target curves are, or what is downloaded.
- Whether the cloud, certificate pinning or any other protection is involved.

The plan in `docs/trueplay-capture-plan.md` tries to find out where data goes between phone and speaker, without reading any message contents. Tracked in issue #271.
