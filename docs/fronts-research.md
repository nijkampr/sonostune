# Front left and right speakers next to a soundbar (#92)

Research only, written 24 Dec 2026. No code, no speaker was touched, nothing is decided. Each point is marked **fact** (written in documentation or in someone's code), **report** (someone says so, we did not see it) or **guess** (our reading).

**Here's the reality:** Sonos does not offer this in its own app. Community answers from Sonos users say a soundbar already has its own left, centre and right, so you cannot add fronts. Two third-party iPhone and Mac apps do it anyway. We found no source code of either, and no one who published the raw data of such a set.

## 1. The calls that change who belongs together

All four live in the `DeviceProperties` service on the speaker. The map is a text of `unit:channels` pieces joined by `;`, where the unit is the `RINCON_...` id.

| Call | Argument | Source |
|---|---|---|
| `AddHTSatellite` | `HTSatChanMapSet`, the whole set: `RINCON_bar:LF,RF;RINCON_a:RR;RINCON_b:LR;RINCON_c:SW`. The bar must be in it. Satellites become hidden. | fact: svrooij's sonos-api-docs, SoCo `_set_satellite_mapping` |
| `RemoveHTSatellite` | `SatRoomUUID`, one `RINCON_...` at a time. The unit becomes visible again. | fact: sonos-api-docs, SoCo `separate_satellite_speakers` |
| `CreateStereoPair` | `ChannelMapSet`: `RINCON_l:LF,LF;RINCON_r:RF,RF`. The right one is hidden. | fact: sonos-api-docs |
| `AddBondedZones` | `ChannelMapSet`, same text. SoCo uses this one, not `CreateStereoPair`, and sends it to the left speaker. | fact: SoCo `create_stereo_pair` |
| `RemoveBondedZones` | `ChannelMapSet` empty, `KeepGrouped` 0. Works on either half. | fact: SoCo `separate_stereo_pair` |

Channel names: LF, RF, LR, RR, SW. SoCo documents the map for a soundbar as `bar:LF,RF;right:RR;left:LR`. Our `src/domain/channels.rs` already reads LF, RF, LR, RR, SW, LTR, RTR and the doubled forms `LF,LF` and `RF,RF`. That matches SoCo and the docs. Our own note `hidden-features.md` lists the same calls as "not used, risk B", which still holds.

**What we did not find:** the exact map a fronts app sends. The docs show no example with a front given to a unit other than the bar. **Guess:** `RINCON_bar:LF,RF;RINCON_x:LF;RINCON_y:RF` or the doubled `LF,LF`, and the bar then stops playing its own front. We cannot tell which without a capture. An open-source project (Roomtone, PR 136) lists "discrete front speakers" as not done, so it did not solve this either.

Other facts from the same sources:

- sonos-api-docs: "Satellites should be of same type", and not all speakers support satellites.
- SoCo says `create_stereo_pair` also works on unlike speakers, which the official app refuses.
- SoCo reads the layout from `GetZoneGroupState`: a member has `ChannelMapSet` (stereo pair) or `HTSatChanMapSet` (home theatre), hidden members have `Invisible="1"`, and the bar's member lists its satellites as `Satellite` children. Fact, SoCo `zonegroupstate.py`. SoCo warns that satellites can send outdated data, so it asks the parent.

## 2. What the room layout shows with fronts

Nobody has published one. What exists:

- report: a forum post on a Beam with a Sub Mini and Era 100 rears says a video of the fronts app showed the new speakers "pop up as fronts in S2" and that they "also seem to disable L/R on the Beam". A reply called it an expensive centre channel. The post is second hand, from a video.
- report: in 2026 a poster said Sonos built the front channels in during its own beta and the apps switch it on. Not checked.
- **Guess:** the bar's `HTSatChanMapSet` carries the extra units, and `channels.rs` would read a front unit as `Front(Left)` and `Front(Right)`. We have no sample to test that.

## 3. What goes wrong

- report: front speakers on Wi-Fi. A Sonos statement, quoted in a forum, says discrete front channels over wireless, close to the bar, cause packet drops "right in the front soundstage". Posters say about one metre away works and closer fails.
- report: grouping two speakers in front (not the fronts calls) gives about 75 ms delay and a stereo mix of everything, so surround and Atmos are lost. This is the plain-grouping case, not bonding.
- report: a third-party fronts app lists "Changing a layout or applying an EQ can clear a measured room tuning". Fact: SoCo says `separate_satellite_speakers` resets the Trueplay tuning of the bar. So Trueplay is lost on a layout change. Both are from documentation, not from a test.
- report: a forum summary says a failed experimental setup can make speakers vanish from the Sonos app or need a factory reset. Second hand, no thread found with the details.
- Lost Sub or rears: **unknown**. `AddHTSatellite` takes the whole set, so a map without the Sub or rears can drop them (guess, from how the argument is built; the docs say the map is the whole set). Apps list fixes for adding and removing subs, so this has been a bug there (report, release notes).
- Firmware updates undoing it: **unknown**. The forum worry is that Sonos could remove it in an update (report, one post). No one reported it happening.
- Which models refuse: **unknown**. The apps' pages name Arc Ultra, Beam Ultra, Amp, Port, Playbar and Beam as supported, and say "not all models may work". Sonos's own surround rule is a matched pair of Era 300, Era 100, One, One SL, Five or Symfonisk, and speakers that are already stereo-paired cannot be added as surrounds (report, forum).
- How people got back: the apps offer undo for each layout (report, store page). The only plain route in the docs is `RemoveHTSatellite` for each unit, then rebuilding the set. A factory reset is the fallback people mention.

## 4. What sonostune needs before a first try

1. A capture of what a fronts app sends: the `AddHTSatellite` body, and the `GetZoneGroupState` before and after. From a set someone already has.
2. A read-only command that shows the layout, units as names and jobs, not ids. `channels.rs` is most of it.
3. A saved state before any change: the whole map, Sub level, rear levels, Trueplay on or off. The AGENTS rule says put it back on every way out, and a test for each way.
4. Trueplay: we cannot restore a tuning, only warn. The message must say so before the person agrees.
5. A fake speaker that accepts the calls, so the use case is tested without a real one.

**What someone with such a set could send us (read only, no tokens, no serial numbers, no ids):**

- Soundbar model, model of each front, rear and Sub, and the Sonos software version.
- The `GetZoneGroupState` text with every `RINCON_` id and address replaced by A, B, C, keeping the attribute names and values for `ChannelMapSet`, `HTSatChanMapSet`, `Invisible`, and the `Satellite` elements.
- Whether the bar still plays its own left and right, and whether the Sub and rears kept working.
- Whether Trueplay was on before and after.
- Which app made the layout, and how they undo it.

`sonostune check` and `sonostune backup` already write a layout without ids, so the person can send that file.

## Unknown

The map for a front, the effect on Sub, rears and Trueplay (tested), what an update does, and the full list of models. The issue text itself could not be read by the tool in this run, so check it for questions not covered here.

## Sources

- svrooij sonos-api-docs, `docs/services/device-properties.md`: https://github.com/svrooij/sonos-api-docs
- SoCo `soco/core.py` and `soco/zonegroupstate.py`: https://github.com/SoCo/SoCo
- Sonos community: "Adding two front surround speakers" (Apr 2024), "Era 100s as fronts on Beam 2 with SonoSequencr", "Hope option for front speakers happen soon", "Feature request front channels"
- App store pages of SonoSequencr and Sonority for Sonos
- Roomtone PR 136, `ChrispyGee/Roomtone`
