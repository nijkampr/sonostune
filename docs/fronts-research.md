# Front left and right speakers next to a soundbar (#92)

Research only, 24 Dec 2026. No code, no speaker touched, nothing decided. **Fact** means written in documentation or code we opened, linked at a fixed commit. **Report** means someone says so and we did not see it. **Guess** is our reading.

We found no published example of the map an app sends for fronts, and no one who published the room layout of such a set. The Reddit threads named in #92 were not read: Reddit answered "blocked" to every request (five threads, through a reader proxy). Two apps do this, and neither shows its code.

## 1. The calls that change who belongs together

All of them are in the `DeviceProperties` service. The map is `unit:channels` pieces joined by `;`, the unit being the `RINCON_...` id.

- **`AddHTSatellite`**, argument `HTSatChanMapSet`, the whole set, bar included: `RINCON_bar:LF,RF;RINCON_a:RR;RINCON_b:LR;RINCON_c:SW`. Satellites become hidden. Fact: [docs](https://github.com/svrooij/sonos-api-docs/blob/ece20b10b007af68df6f10087f855b5d13773720/docs/services/device-properties.md?plain=1#L66-L84), [SoCo call](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/core.py#L2006).
- **`RemoveHTSatellite`**, argument `SatRoomUUID`, one unit per call. Fact: [docs](https://github.com/svrooij/sonos-api-docs/blob/ece20b10b007af68df6f10087f855b5d13773720/docs/services/device-properties.md?plain=1#L372-L390), [SoCo](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/core.py#L2037).
- **`CreateStereoPair`** and **`AddBondedZones`**, argument `ChannelMapSet`: `RINCON_l:LF,LF;RINCON_r:RF,RF`. Fact: [docs](https://github.com/svrooij/sonos-api-docs/blob/ece20b10b007af68df6f10087f855b5d13773720/docs/services/device-properties.md?plain=1#L86-L104) for `CreateStereoPair`. The docs list [`AddBondedZones`](https://github.com/svrooij/sonos-api-docs/blob/ece20b10b007af68df6f10087f855b5d13773720/docs/services/device-properties.md?plain=1#L50-L64) without an explanation or an example. SoCo uses that one and says it also works on unlike speakers, [unlike the official apps](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/core.py#L1958).
- **`RemoveBondedZones`**, `ChannelMapSet` empty and `KeepGrouped` 0, on either half. Fact: [SoCo](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/core.py#L1985).

The docs add: not all speakers support satellites, and satellites should be the same type ([line 84](https://github.com/svrooij/sonos-api-docs/blob/ece20b10b007af68df6f10087f855b5d13773720/docs/services/device-properties.md?plain=1#L84)).

**Reading the layout.** A member of the zone group state has `ChannelMapSet` (stereo pair) or `HTSatChanMapSet` (home theatre), hidden members have `Invisible="1"`, and a bar lists its satellites as `Satellite` children. Fact: SoCo [attribute names](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/zonegroupstate.py#L84-L85), [Invisible](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/zonegroupstate.py#L419), [Satellite](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/zonegroupstate.py#L457). Satellites can send outdated data, so SoCo asks the parent ([line 18](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/zonegroupstate.py#L18)).

**Our own code.** Fact: `Job::of_channels` in [src/domain/channels.rs](https://github.com/nijkampr/sonostune/blob/beaf58d39a901593e0e589ded72ee58e53956da9/src/domain/channels.rs#L75-L81) reads a unit with `LF` alone as `Front(Left)`, `RF` alone as `Front(Right)` and `LF,LF` as `PairLeft`. `Channels::read` calls it for each unit in the map ([line 169](https://github.com/nijkampr/sonostune/blob/beaf58d39a901593e0e589ded72ee58e53956da9/src/domain/channels.rs#L169)), so a front on a unit other than the bar already reads as a front. Nothing has tested that against a real set.

**Unknown:** the map an app sends for fronts. **Guess:** `RINCON_bar:LF,RF;RINCON_x:LF;RINCON_y:RF`, with the bar giving up its own front. **Another guess:** the fronts are a stereo pair inside the set, because one store page says you can "use a stereo pair as a home theater's fronts" ([Sonority](https://apps.apple.com/us/app/id6785994018)). The Roomtone project lists [discrete fronts as not done](https://github.com/ChrispyGee/Roomtone/pull/136) and tried nothing on real speakers.

## 2. What the room layout shows with fronts

No one published one. One report: a forum post on a Beam with Era 100 rears says a video showed the new speakers "pop up as fronts in S2" and seem to disable L/R on the Beam ([thread](https://en.community.sonos.com/home-theater-229129/era-100-s-as-fronts-on-beam-2-with-sonoseqencr-6927943)). Second hand, from a video. **Guess:** extra units in the bar's `HTSatChanMapSet`.

## 3. What goes wrong

- **Sonos does not offer it.** Report: a reply says a soundbar already has left, centre and right, so the answer is no ([thread, Apr 2024](https://en.community.sonos.com/home-theater-229129/adding-two-front-surround-speakers-6891432)). The same thread says two plainly grouped speakers in front get about 75 ms delay and a stereo mix, so surround and Atmos are lost. That is grouping, not the fronts calls.
- **Wireless fronts drop out.** Report, second hand: a poster passes on a reply by Sonos that discrete fronts over Wi-Fi, close to the bar, cause dropouts "right in the front soundstage". The same reply says there was a test version with fronts, and that parts of it are still in the software. One poster says three feet is about the least that works ([thread](https://en.community.sonos.com/home-theater-229129/just-putting-it-out-there-hope-option-for-front-speakers-happen-soon-6931654)).
- **Trueplay is lost.** Fact: SoCo's docstring says removing satellites "will reset the Trueplay tuning" ([line 2029](https://github.com/SoCo/SoCo/blob/a7203515388ac3a81b6305b9f1f0e253fc27b141/soco/core.py#L2029)). Report: an app's store page says changing a layout "can clear a measured room tuning" ([Sonority](https://apps.apple.com/us/app/id6785994018)).
- **Lost Sub or rears.** Not reported by anyone we read. **Guess:** `AddHTSatellite` takes the whole set, so a map that leaves them out may drop them. Report: the release notes of one app mention fixes for adding and removing subs ([SonoSequencr](https://apps.apple.com/gb/app/id967043604)).
- **Factory reset, firmware updates, refused models.** Unknown. We found no source for any of these. The apps' pages say "not all models may work" (SonoSequencr, for mobile speakers) and name Arc Ultra, Beam Ultra and Playbar in their notes. One forum poster worries an update could remove the feature, which is a worry, not an event.
- **Getting back.** Report: Sonority's store page says every layout can be undone in the app. SonoSequencr's page says it can remove and add front speakers, and nothing about undo. In the docs the plain route is `RemoveHTSatellite` for each unit, then building the set again.

## 4. What sonostune needs, and what someone with such a set can send

Before a first try:

1. A capture of what an app sends (the `AddHTSatellite` body) and the layout before and after. That is ours to make on a set we can use. Please do not send one: it holds ids and addresses.
2. A read-only command that shows the layout by job, not by id.
3. A saved state before any change (the whole map, Sub and rear levels, Trueplay on or off), put back on every way out, with a test for each way.
4. A warning that Trueplay cannot be restored.
5. A fake speaker that accepts the calls.

**Please do not send a backup file.** It holds unit ids and room names ([src/domain/backup.rs](https://github.com/nijkampr/sonostune/blob/beaf58d39a901593e0e589ded72ee58e53956da9/src/domain/backup.rs#L8-L18)).

**What to send, read only:**

- The lines of `sonostune check` under "What each speaker does in this room". They name the model and the job of each speaker, and the report hides unit ids and masks addresses. This part is newer than 0.5.1, so it needs the next release. Take out the room name if you want to keep it to yourself.
- The Sonos software version, and which app made the layout.
- Whether the bar still plays its own left and right, and whether Sub and rears kept working.
- Whether Trueplay was on before and after.

For people who read the layout themselves: the `ChannelMapSet` or `HTSatChanMapSet` value with the units called A, B and C, which units are `Invisible`, and which are `Satellite` children of which. No ids, addresses, room names, serial numbers or tokens. The layout text can hold more than the map, so copy only the named attributes.
