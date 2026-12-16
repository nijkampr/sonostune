# Trueplay: plan to see where data goes during a tune

Status: a plan. Nothing here has been run. Read `docs/trueplay-reverse-engineering.md` (the speaker side) and `docs/trueplay-phone-app.md` (the names in the iPhone app) first. Tracked in issue #271.

## Goal

Find out **whether data goes between the phone and the speaker during a tune, and if so where**: which port, in which direction, how much and when. That is all. It is a count of packets and bytes, not a recording of what is in them.

## The rule that shapes everything

A tune's traffic may carry account tokens. sonostune never reads, logs or stores account tokens (AGENTS.md). So this plan **may not store or show message contents**. Every choice below follows from that:

- Only packet headers are printed: addresses, ports, sizes and times.
- Nothing is written to a capture file.
- No traffic is redirected, decoded or broken open.

If the headers show something worth reading, reading contents is a separate decision with its own plan. It is not part of this one.

## Words used here

- **TCP:** the usual way two devices keep a connection open and send data over it.
- **Port mirror:** a setting on some network switches that sends a copy of one port's traffic to another port.
- **Switch port:** the socket on the switch a cable plugs into.
- **Header:** the part of a network packet that says who sends it to whom, on which port, and how big it is. The contents come after it.
- **TLS:** the encryption on port 1443. Its contents cannot be read without breaking it, and this plan does not try.
- **Quick Tune:** Trueplay measured with the speaker's own microphones, started from the Sonos app. Sonos's support pages list it for Android, for some speakers.
- **Advanced Tuning:** Trueplay measured by walking around the room waving an iPhone, which records. iPhone only.

## What you need

- A speaker on a **cable**, plugged into a switch that has a port mirror setting. Many home switches do not have one. Without both, this plan cannot be done. A Wi-Fi speaker does not work, because its traffic never passes a switch port you can copy.
- A computer plugged into the mirror's target port, with `tcpdump`.
- The phone and the speaker on the same network. Give both a fixed address (or note the current ones). Phones that use a different private Wi-Fi address per network can change theirs, so check it right before the run.
- Everyone who lives there knows, see "Ask first".

**What this sees.** Only traffic that passes the speaker's switch port. A phone on Wi-Fi talking to a cabled speaker passes it. Traffic from the phone to the internet does not, and is not part of this.

**What we do not do.** No ARP spoofing, no tools that sit between the phone and the speaker, no TLS interception, no certificate tricks. We only listen at the port.

## Ask first

- **The phone's owner agrees.** It is their phone and their traffic, even though only headers are looked at.
- **Everyone who lives there agrees.** A tune plays loud test sounds from the speaker for a minute or more. Tell them when.
- **The speaker's owner agrees, and knows the old tuning will be gone.** The tune is run from the Sonos app as normal, and the app replaces the tuning the speaker has now. sonostune can't put the old one back: on firmware 98.1 a saved tuning holds no coefficients. The only way to get a tuning again is to run Trueplay again, and the result can be different.
- sonostune itself changes nothing on the speaker.

## Order

1. **Your own Android phone with Quick Tune first.** It is the easiest to arrange. Note how many packets and bytes flow, in which direction, and when in the tune.
2. **An iPhone with Advanced Tuning after,** with the same speaker. Compare the amounts and the timing with the Android run.

Also capture about a minute with the app open and **no tune running** before each tune. The app talks to the speaker all the time, and this is the baseline to compare against.

Run sonostune's `tuning watch` beside it (`sonostune tuning watch --for 30m`). It only listens and reads, and keeps the `RoomCalibration` values. On firmware 98.1 it has given no coefficients (the one recorded Quick Tune gave only on and available flags). It is here to line up timing, not because we expect it to show more.

## The command

```
sudo tcpdump -i IFACE -nn -q -tt -s 54 'tcp and host SPEAKER_IP and host PHONE_IP'
```

Replace `IFACE` with the computer's network interface that is plugged into the mirror port, and the two addresses with the speaker's and the phone's. In plain words, from the local `tcpdump` manual:

- `-i IFACE`: listen on that interface.
- `-nn`: do not turn addresses or ports into names. Lines stay short and no lookups go out.
- `-q`: quick output. Prints less of each packet's protocol.
- `-tt`: print the time as seconds, so the timing can be compared. (`-t` prints no time at all, which would lose the one thing this run is for.)
- `-s 54`: keep only the first 54 bytes of each packet, which is the headers of a plain network packet and none of its contents. This is a second guard: contents are not printed anyway, because the command never asks for them. The number fits IPv4 addresses (like 192.0.2.10). With IPv6 addresses the line is cut short and shows `[|tcp]`, so use the IPv4 ones. Do not make the number bigger: then contents can fit in.
- The quoted filter keeps only TCP between the two addresses, so nothing else is looked at. It keeps every port on purpose: which port is used is one of the questions. The known ones are 1400 (older connection, not encrypted) and 1443 (newer, encrypted). Traffic that is not TCP is missed.

**Not used, on purpose:** `-w` (writes a capture file), `-A`, `-x`, `-X` (print contents). Do not add them.

The printed lines hold times, addresses, ports and sizes. Keep them in a text file if you like. They are not secret, but keep your home addresses out of public places.

## What each outcome would mean, and what it can't tell

- **Steady traffic on port 1400 during the tune, in both directions.** The phone and the speaker talk plainly over the older local connection. It can't tell what they say.
- **Traffic on port 1443.** The phone uses the newer, encrypted local connection. It can't tell which commands go through it, or whether any of them is a tuning.
- **A burst of data from the phone to the speaker near the end of the tune.** Fits a result being sent to the speaker. It can't tell that it is a tuning, or what format.
- **A burst from the speaker to the phone during the tune.** Fits the speaker sending what it recorded to the app, as the Quick Tune names might suggest (an open question in `docs/trueplay-phone-app.md`). It can't tell what was sent.
- **Traffic on another port.** A connection these notes do not know yet. Write down the port and on which side it is. It can't tell what it is for.
- **Little or nothing beyond the baseline.** Phone and speaker may hardly talk during a tune, or the data goes by another way. It can't tell where: other routes, such as a Sonos server on the internet, are not in this capture. One run on one speaker also does not show what other speakers do.
- **Different amounts in the Android run and the iPhone run.** Says the two tunes use the connection differently. It can't tell why.

In every case the result is about amounts and timing, never contents.

## Afterwards

Write the result in issue #271, also if it is nothing: ports seen, directions, rough byte counts, timing against the tune, and which phone and tune it was. Leave out addresses and anything that looks like a token.

## Not part of this

- Reading contents of what is sent. A separate decision, with its own plan and its own handling of tokens.
- Writing anything to a speaker with sonostune or by hand.
- The security research on Sonos hardware, which opens the speaker itself (see the list in `docs/trueplay-reverse-engineering.md`).
