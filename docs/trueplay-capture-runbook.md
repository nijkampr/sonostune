# Trueplay capture runbook: record one real tune on your own network

Status: a plan, not a result. Nothing here has been run yet. It is written so that a single Advanced Tuning run, on a borrowed iPhone, on your own network, settles the questions the other two docs leave open. Read `docs/trueplay-reverse-engineering.md` and `docs/trueplay-phone-app-teardown.md` first. This doc is the method for the capture both of them point at, tracked in issue #271.

This is interoperability work on your own speakers and your own network. It reads traffic between a phone and a speaker you own. It changes nothing on the speaker and writes nothing back.

## Why a capture is needed at all

The two companion docs leave one gap, and it is the same gap from both sides.

- The speaker side (reverse-engineering doc, firmware 98.1): the change notices carry only `SonarEnabled` and `SonarCalibrationAvailable`. No ID, no coefficients, no mode. `GetRoomCalibrationStatus` gives only on/off and available/not. So the coefficients do not come out of the speaker through the notice path on current firmware.
- The phone side (app teardown doc): the modern calibration is called Trueroom and its symbols name an authenticated, certificate-pinned cloud connection. Static analysis stops there.

So on current firmware the coefficients are neither in the notices nor readable from the app binary. The one place they still have to appear is on the wire, during a real tune, between the phone and the speaker. That is what this runbook records.

The teardown doc's "borrowed-iPhone play" assumed sonostune could read the coefficients from the RenderingControl `LastChange` event during the tune. On firmware 98.1 that event does not carry them. This runbook is the correction: watch the network, not the notices.

## What was checked on firmware 98.1 (15 December 2026, read only)

One Arc Ultra, software `98.1-83231`, model S45, on one network. One speaker, one read, so this shows what that speaker did and not what every speaker does.

- **The modern local API is there, and the public key opens it.** `GET http://<speaker>:1400/info` returns the newer discovery record: `restUrl https://<speaker>:1443/api` and `websocketUrl wss://<speaker>:1443/websocket/api`, with `credentialTypeAllowed: API_KEY` and `allowGuestAccess: true`. With no `X-Sonos-Api-Key` header, every call answers `ERROR_API_KEY_VALIDATION_FAILED` ("Invalid api key", HTTP 400). With the header set to `123e4567-e89b-12d3-a456-426655440000`, the same calls answer. That value is Sonos's own documented example key, the one Home Assistant's `sonos-websocket` package ships and the one its speakers accept for local control. It is public, not a secret pulled from anywhere. So the port 1443 wall is a header, not encryption, and the header is known. The July 2025 change that can require a client certificate (community reports) was not in force on this speaker: it answered a 400 on a bad key, not a 401 demanding a certificate. See the next section for what opened up.
- **The speaker advertises the self-tune in its feature list.** The same discovery record lists device features `ROOM_DETECTION_CHIRP`, `EQ_COLLECTION` and `HEIGHT_CHANNEL_TUNING`. `ROOM_DETECTION_CHIRP` is Quick Tune, the speaker's own microphones. The capability is in the speaker. What is missing on Android is the command that starts it, and that command is what a capture would show.
- **`GET /getDSP` is access-locked on this firmware.** Every HTTP method, an empty body, an XML body, a JSON body, a dozen query-parameter guesses, and the exact call the one working open-source client uses (`GET /getDSP` with `Accept: text/xml`, from hermes-gadget/Moggie's `tools/dsp-capture.py`) all answered HTTP 500. `GET /getDSP/0` answered 404, so the path is exactly `/getDSP`. The Moggie client reads this endpoint fine, but only on old firmware (57.10), and its own notes flag that newer firmware locks the local htdocs. That matches what this speaker does: the handler is present but refuses on 98.x. So the read path is not a matter of the right header or parameter. It is shut, and only a capture or a decrypted `anacapad` binary opens it. For reference, on the firmware where it does answer, the format is `<DSP>` with nested `<block name="...">` and leaf `<parameter name="..." value="v1,v2,..."/>` (for example a `crossover` block with `type=lowpass2`, `freq=2500`, `q=0.707`), which is the same idea as the 2017 `custom` biquad block in the reverse-engineering doc.

The short version: the coefficients travel on the local link between phone and speaker, over one of two channels. One is plain HTTP on port 1400 (`putDSP`, `getDSP`, `sonarctl`, the `x-rincon-sonarcal` test tone). One is TLS on port 1443. The capture's first job is to find out which, because that decides how much you can read.

## What the port 1443 API opened up (15 December 2026, read only)

With the public key set, the local API answered on this Arc Ultra. Everything below was read with GET, on the owner's own network. Nothing was set.

- **`GET /api/v1/households/local/groups`** and **`/api/v1/players/local/info`** returned the normal control-API group list and the discovery record. So the key is accepted and the standard namespaces work locally.
- **`GET /api/v1/players/<id>/homeTheater/options`** returned, in full:

  ```json
  {"_objectType":"homeTheaterOptions","nightMode":false,"enhanceDialog":false,
   "enhanceDialogLevel":4,"groupingLatency":75,"enableTrueRoom":false,
   "enableVirtualHeight":false}
  ```

  `enableTrueRoom` and `enableVirtualHeight` are the two that matter. Neither is in the legacy RenderingControl surface. `enableTrueRoom` is the current-generation room-correction toggle (Trueroom), the newer name for what RenderingControl still calls `RoomCalibrationEnabled`. `enableVirtualHeight` is a height-virtualisation toggle. The `homeTheater` path answered 405 to GET, so it takes a POST (a set), which is how you would write these back. This runbook does not write them.
- **`GET /api/v1/players/<id>/settings`** returned a settings tree (`playerUI`, `playerBasic`, with `statusLight` and `buttonLockState`, each with a schema version and an eTag). More surface, not calibration.
- **No calibration namespace at the REST layer.** `roomCalibration`, `calibration`, `trueplay`, `trueroom` and `tuning` under the player all answered 404. So the self-tune is not a plain REST resource. The trigger is either a websocket command (the `wss://<speaker>:1443/websocket/api` side, which this pass did not drive) or a `homeTheater` set. Finding the exact command is the next step, and a capture (below) is the surest way to see it.

So the modern local API gives Android two toggles the old surface did not (`enableTrueRoom`, `enableVirtualHeight`) and a settings tree, all behind a known public key. It does not, by itself, give the coefficients or the self-tune trigger. Those still need either the websocket command set or a capture.

One more thing worth knowing, because it changes who you need to borrow: Sonos ships **Quick Tune to Android** on exactly this hardware (Arc Ultra, Era 100 and 300, Beam, per Sonos support), using the speaker's own microphones, with the microphone switch on. Advanced Tuning (the phone wave) stays iPhone only. So the self-tune that uses `ROOM_DETECTION_CHIRP` can be run from the owner's own Android phone.

But the two tunes put different things on the wire, and this decides which one to capture for which goal. It was measured on 14 December 2026: a real tune ran on this system while sonostune watched the UPnP event channel, and the watch saw only the four booleans flip (`SonarEnabled`, `SonarCalibrationAvailable`, `RoomCalibrationEnabled`, `RoomCalibrationAvailable`), no coefficients, no ID, no mode. The whole tune finished in about 90 seconds, which is Quick Tune, not the per-position phone wave.

- **Quick Tune (Android, speaker microphones).** The speaker measures, computes and stores the correction itself, in the on-device `spectralcoeffs` file. The coefficients never cross the network. A capture of a Quick Tune gives you the trigger command (`RoomDetectionStartChirping` and `roomDetection/chirp/{playId}`), which is what you need to start a self-tune from Android, but not the coefficients.
- **Advanced Tune (iPhone wave).** The phone computes the correction and sends it to the speaker. That transfer is the only moment the coefficients are on the wire. This is the capture to run if the goal is the coefficients themselves, and it needs a borrowed iPhone.

So pick the tune by what you are after: the trigger (Quick Tune, your own Android phone) or the coefficients (Advanced Tune, a borrowed iPhone).

## Prior art: where the internals actually live

A web search for the port 1400 DSP endpoints (`getDSP`, `putDSP`, `sonarctl`), the `anacapad` daemon, the `sonarEQ.xml` file and the `x-rincon-sonarcal` test tone returns nothing. Sonos firmware is closed and, on current hardware, encrypted, so there is no public teardown of the DSP format. That is not a gap in the search. It is the state of the world.

The people who have actually opened these speakers are security researchers, not audio hackers, and their work is the realistic route to the DSP format if the capture below does not yield it:

- Synacktiv, "Dumping the Sonos One smart speaker": a UART pad, a `telnetd` script, `/etc` bind-mounted from writable `jffs`, firmware encrypted. https://synacktiv.com/publications/dumping-the-sonos-one-smart-speaker
- NCC Group, Black Hat USA 2024 Sonos whitepaper: the U-Boot console password is hashed in the binary on newer units. https://nccgroup.com/media/uzbp3ttw/bhus24_sonos_whitepaper.pdf
- ret2, Pwn2Own SOHO 2024 Sonos exploit write-up. https://blog.ret2.io/2025/06/11/pwn2own-soho-2024-sonos-exploit/
- HITB 2023, "Smart Speaker Shenanigans: Making the Sonos One Sing Its Secrets".
- Trend Micro, "The Sound of a Targeted Attack": older Play:1 diagnostics on port 1400 (ping, traceroute, mDNS), since reduced.
- trulyspinach/sonos-fenway: UART and telnet are off on production units; diagnostic firmware gives a UART root shell; files can be placed in `jffs` over the network. https://github.com/trulyspinach/sonos-fenway

These are hardware teardowns (open the case, solder to a UART pad) on earlier models, and current firmware is encrypted on top. That is a separate project from this one, and a heavier one. It is listed so the next person does not repeat the web search and find the same empty page.

## The command surface is named, even if the wire shape is not

Two community repos go further than the security papers and are worth reading before any capture, because they name the exact commands the capture should expect to see.

- **hermes-gadget/Moggie** (https://github.com/hermes-gadget/Moggie), `docs/AUDIO.md` and `tools/dsp-capture.py`. Confirms `GET /getDSP` returns the whole filter graph as XML and `POST /putDSP` writes it back, on firmware where the endpoint is open (57.10, a Play:5 Gen 1). Confirms the format shape above. Does not have the `/putDSP` body shape written out, and flags that newer firmware locks the endpoint.
- **BookCatKid/anacapad-internals** (https://github.com/BookCatKid/anacapad-internals), documenting `anacapad` build `86.10-80260`, one generation off this speaker's `98.x`. This is the closest thing to a map of the current daemon. From its notes, the room-correction and DSP control surface includes:
  - `RoomDetectionStartChirping` and `RoomDetectionStopChirping`, and `roomDetection/chirp/{playId}`. This is the self-tune trigger: the command that makes the speaker play the detection chirp and listen with its own microphones. This is what Quick Tune calls.
  - `trueplay` / `trueroom` and `GetRoomCalibrationStatus` / `SetRoomCalibrationStatus`.
  - `setPersistentEQ` and `save_eq_presets`: a write path for a custom EQ that survives a reboot.
  - `/sonarctl`, `/sonar-tone`, `/drc`, `/putDSP`: the rest of the DSP control group.
  - A Trueplay `spectralcoeffs` calibration file (the stored result).

What is still missing is the literal wire shape of each: the service and SOAP action or the HTTP body each one takes, and which are reachable on the LAN without the API key. The repo names them but does not give a replayable request for all of them. Getting that is the next step, and there are two honest ways to it: read the exact handler in `anacapad-internals` (or the `anacapad` binary it was built from), or capture a real Quick Tune run (below) and watch these commands go by.

A warning that the earlier endpoints did not need: these are not reads. `RoomDetectionStartChirping` makes the speaker emit sound. `setPersistentEQ`, `save_eq_presets` and `putDSP` change the speaker and the change persists. The project rule is to never leave a speaker changed, and a made-up EQ written with `setPersistentEQ` or `putDSP` on current firmware is exactly the untested write the reverse-engineering doc warns against. Read and capture first. Do not fire these to see what happens.

## The plan

### 0. What you need

- The speaker, a borrowed iPhone with the Sonos app, and the machine running the capture, all on the same network.
- A way to see the traffic. Two options are below. The port-mirror option is cleaner; the ARP option needs no special hardware.
- `tcpdump` or Wireshark. `bettercap` only for the ARP option.
- A tuning already backed up is not possible here (the saved tuning holds no coefficients on this firmware), so do not count on sonostune to put anything back. Leave the speaker alone except for running the tune from the app.

### 1. Put the phone and speaker on a link you can see

Either:

- **Port mirror (preferred).** If your switch can mirror ports, mirror the speaker's port to the capture machine's port. This is passive: the phone and speaker talk directly, you only listen. Nothing on the network changes.
- **ARP option (no special switch).** Run `bettercap` on the capture machine and ARP-spoof so the phone's and speaker's traffic to each other passes through the capture machine. This is your own network and your own devices. It does change what the two devices believe about each other's address for the length of the capture, so turn it off when you are done. Plain `arp.spoof` on the two addresses, with `net.sniff on`, is enough.

Do not try to man-in-the-middle the TLS on port 1443 with your own certificate. The app will refuse it (that is the pinning the teardown doc describes), and getting past that needs an instrumented phone, which is the wall this runbook is built to avoid. Record the TLS as it is; do not try to break it.

### 2. Start recording, then run the tune

1. Start the capture, filtered to the two devices and the two ports: `tcpdump -i <iface> -w tune.pcap 'host <speaker> and host <phone> and (port 1400 or port 1443)'`.
2. On the borrowed iPhone, run an Advanced Tune (the wave) from start to finish, then let it hand off to Quick Tune if it offers.
3. Stop the capture. Hand the phone back.

### 3. Read what you caught

Open `tune.pcap` in Wireshark. Look for, in this order:

- **A `POST /putDSP` on port 1400.** This is the prize. It is plain HTTP, so the body is right there. If the modern app still writes the tuning this way, the body is the coefficient block in the clear, in the format the reverse-engineering doc describes. Save the body.
- **`GET /getDSP` or `/sonarctl` on port 1400.** These show the exact arguments that the 500 above was missing. Even if the write goes elsewhere, this tells you how to read the filter tree, which no amount of guessing gave up.
- **The test tone fetch.** A request for the chirp file (`x-rincon-sonarcal:testtone` or similar). This confirms the stimulus and where it is served from.
- **Traffic to port 1443.** If the coefficients are not in any port 1400 request, the write has moved to the TLS API. You will see the connection and its timing but not the body. That is still a result: it tells you the cleartext path is gone on this firmware and the next step needs an instrumented phone, not a network capture. Record it so the finding is not a guess.

### 4. Decode the block

If you got a `putDSP` body, feed the `custom` biquad values to `docs/sonar_codec.py` and check them against the format in the reverse-engineering doc. That is Sonos's own ground-truth output for your room, in the exact wire format, which is what both companion docs were after.

## Handling what you record (read this before you capture)

A tune capture will contain account tokens. The Trueroom calls carry an `authorization` argument, and the traffic to Sonos will hold credentials. The project rule is that account tokens are never read, logged or stored, and that rule applies to you and the pcap too.

- Keep the pcap on the capture machine. Do not commit it, do not attach it to an issue, do not paste it into a chat.
- When you quote a finding (an endpoint, a header name, the shape of a `putDSP` body), strip the token values first. Names and structure, not secrets.
- A `putDSP` body is coefficients, not credentials, and is safe to keep. The TLS session to Sonos and any `authorization` header are not. Delete the pcap when you have what you need.

## What one good capture closes

- The "How the Sonos app writes a tuning on current firmware" item in the reverse-engineering doc's "Still open" list.
- The exact `getDSP` arguments, so the read path works without guessing.
- Whether current firmware still uses the same coefficient layout and the same block and element names.
- Issue #271, the recorded iPhone run.

It does not need a jailbreak and it does not need the app binary decrypted. It needs one tune, on your own network, recorded once.

## Safety and legal note

Same footing as the companion docs. This records traffic between a phone and a speaker you own, on your own network, to understand a format so you can build the same kind of feature in your own tool. No copy protection is circumvented: the port 1400 traffic is already in the clear, and the port 1443 traffic is recorded as-is, not broken. Nothing is written to the speaker. The one real risk is the tokens in the capture, handled above. Do not turn a captured block into a tuning you write back to a speaker on current firmware; the reverse-engineering doc explains why that is not safe yet.
