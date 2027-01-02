# What people read when a run that was killed halfway is put right (src/app/recover.rs).
# A message is whole sentences with named values. The commands and file names in them are made by the
# program and passed in, so they are never changed by a translation.
#
# For translators: { $name } is a value the program fills in. Keep every name as it is and move it where
# your sentence needs it. A word in [ ] inside a { $name -> ... } block is a key the program picks: keep
# the keys as they are and translate only the text after them. The line with * is the one used when no
# key fits.

## Putting the speaker back after a run was cut short

# Said first in every message about a speaker that is not back. The window shows it as a problem.
recover-stuck = De speaker staat nog niet weer zoals hij stond.

# { $why } is the reason from the computer, for example "disk full".
recover-no-note = Kon niet opslaan hoe de speaker stond ({ $why }). Als sonostune halverwege wordt afgesloten, kan het dus niets zelf terugzetten. Aan het eind zet het alles wel terug.

# { $room } is a room name. { $age } is how long ago, for example "7 hours". { $before } is the volume the room had before the fade.
recover-fade-old = Een fade op { $room } is { $age } geleden halverwege gestopt. Dat is te lang geleden om te weten of je het sindsdien zelf hebt veranderd, dus de muziek en het volume zijn zo gelaten. Het volume vóór de fade was { $before }. Zet het zelf terug in de Sonos-app als je dat wilt.

# { $room } is a room name. Said when a clock rule has switched a profile on in the room, and a measurement, a fade, an announcement or a blind test would have to undo it.
recover-clock-holds = Op { $room } staat nu een profiel van een tijdregel aan. Daarom is er niets gestart en niets veranderd. Wacht tot de tijd van de regel voorbij is en probeer het dan opnieuw.

# { $room } is a room name. { $why } is the reason from the computer, for example "can't read clock.txt".
recover-clock-unreadable = Kon niet nagaan of er een profiel van een tijdregel aanstaat op { $room } ({ $why }). Daarom is er niets gestart en niets veranderd. Controleer of de instellingenmap gelezen kan worden en probeer het opnieuw.

# { $why } is the reason from the computer, for example "disk full".
recover-refuse-no-note = Kon de notitie niet opslaan waarmee sonostune je speaker na een crash terugzet ({ $why }). Daarom zijn we niet begonnen en is er niets veranderd. Controleer of je in de instellingenmap kunt schrijven en probeer het opnieuw.

# { $file } is the path of the note file. { $command } is a command to type, for example sonostune recover --forget --room "Den". Keep it exactly as it is.
recover-way-out-file = Wil je het terugzetten overslaan? Verwijder dan { $file }. Dat werkt ook als de speaker uit staat. Of voer dit uit: { $command }. Allebei laten de speaker zoals hij nu staat.
# { $file } and { $other } are the paths of the two note files (the room's own and a job's). { $command } is a command to type. Keep it exactly as it is.
recover-way-out-files = Wil je het terugzetten overslaan? Verwijder dan { $file } en { $other }. Dat werkt ook als de speaker uit staat. Of voer dit uit: { $command }. Dat haalt beide weg. Allebei laten de speaker zoals hij nu staat.
# { $command } is a command to type. Keep it exactly as it is.
recover-way-out-command = Wil je het terugzetten overslaan? Voer dan dit uit: { $command }. De speaker blijft zoals hij nu staat.

# { $why } is the reason from the computer.
recover-note-stays = De notitie kon niet worden verwijderd ({ $why }), dus hij wordt bij de volgende start opnieuw bekeken.
# { $file } is the path of the note file.
recover-note-stays-file = De notitie kon niet worden verwijderd ({ $why }), dus hij wordt bij de volgende start opnieuw bekeken. Verwijder { $file } zelf.

# { $room } is the name of the room. { $why } is the reason from the computer.
recover-lock-failed = Er is een notitie over een taak voor { $room } die halverwege stopte, maar we konden de kamer niet vergrendelen ({ $why }). We weten dus niet of er nog een taak mee bezig is. We hebben niets teruggezet.
recover-unreadable = Er is een notitie over een taak voor { $room } die halverwege stopte, maar die is nu niet te lezen ({ $why }). We proberen het bij de volgende start opnieuw.
recover-unreachable = Een taak voor { $room } stopte halverwege en we konden de speaker niet bereiken om alles terug te zetten. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit. We proberen het bij de volgende start opnieuw en zetten alleen terug wat nog van ons lijkt.

# { $why } says what is wrong with the note, for example "it is dated in the future".
recover-unusable = Een notitie over een taak voor { $room } die halverwege stopte, was niet bruikbaar ({ $why }). We hebben hem verwijderd en niets veranderd. Is sonostune midden in iets afgesloten? Controleer dan het volume, Trueplay en de bron van { $room } in de Sonos-app.
recover-unusable-kept = Een notitie over een taak voor { $room } die halverwege stopte, was niet bruikbaar ({ $why }). We hebben niets veranderd. Is sonostune midden in iets afgesloten? Controleer dan het volume, Trueplay en de bron van { $room } in de Sonos-app.

# { $age } is a length of time made by the recover-age messages, for example "3 hours". { $held } says what the note held, for example "sub was 4".
recover-too-old = Er stond nog een notitie over een taak voor { $room } die { $age } geleden halverwege stopte. Daarin stond: { $held }. Dat is te lang geleden om zelf iets terug te zetten, dus we hebben niets veranderd en de notitie verwijderd. Controleer { $room } in de Sonos-app.
recover-too-old-kept = Er stond nog een notitie over een taak voor { $room } die { $age } geleden halverwege stopte. Daarin stond: { $held }. Dat is te lang geleden om zelf iets terug te zetten, dus we hebben niets veranderd. Controleer { $room } in de Sonos-app.

# { $count } is a whole number. The keys are Fluent's plural categories for your language.
recover-age-days = { $count ->
    [one] { $count } dag
   *[other] { $count } dagen
  }
recover-age-hours = { $count ->
    [one] { $count } uur
   *[other] { $count } uur
  }
recover-age-minutes = { $count ->
    [one] { $count } minuut
   *[other] { $count } minuten
  }

recover-ended-auto = De automatische profielen voor { $room } zijn de vorige keer niet afgemaakt (sonostune werd afgesloten of de computer viel uit).
recover-ended-measure = De meting van { $room } is de vorige keer niet afgemaakt (sonostune werd afgesloten of de computer viel uit).
# { $list } is a list of short items made by the recover-item and recover-now messages, separated by commas, for example "volume 20, Trueplay on".
recover-put-back = Teruggezet: { $list }.
recover-left-alone = Met rust gelaten, omdat het sindsdien is veranderd: { $list }.
recover-failed = Kon niet terugzetten: { $list }. Zet dat zelf terug in de Sonos-app, of we proberen het bij de volgende start opnieuw.

# { $setting } is the name of a setting, for example "sub". { $value } is its value, for example "+4".
recover-now = { $setting } is nu { $value }
# Said in the list of what was put back or couldn't be: the fade started the music, so it is paused again.
recover-item-pause = de muziek op pauze
# { $level } is a number.
recover-item-volume = volume { $level }

# { $name } is the name of a setting and { $value } its value, for example "sub +4". Made for the list of what was put back.
recover-item-setting = { $name } { $value }
# { $label } is the name of a source, for example "TV".
recover-item-source = de bron ({ $label })
# Said in the list of what was put back: a run was cut short while the TV input was stopped for the quiet room, and it was started again.
recover-item-tv-start = de tv-ingang, weer aan het spelen
# The group a rule made, in the list of what was put back.
recover-item-group = de groep

# { $name } is the name of a setting the speaker has but could not be read. Whole sentence for the person, said when a put-back can't tell if the setting is back.
recover-unread = We konden { $name } van de speaker niet lezen, dus we weten niet of het terug is. Controleer het in de Sonos-app. Bij de volgende start kijken we opnieuw, en dit verdwijnt vanzelf zodra we de instelling kunnen lezen.

# { $other } is the name of a room. { $hint } is a whole sentence that says how to join the group by hand.
recover-group-other = { $room } is niet terug in zijn groep gezet, want het apparaat op het oude adres van { $other } is niet meer { $other }. { $hint }
recover-group-silent = { $room } is niet terug in zijn groep gezet, want er antwoordde niets op het oude adres van { $other }. { $hint }

# { $hint } is a whole sentence that says how to join the group by hand.
recover-group-unread = We konden niet nagaan met welke kamers { $room } speelt, dus we hebben de kamer niet terug in zijn groep gezet. Bij de volgende start kijken we opnieuw. { $hint }

# { $volume } is a number. { $name } is the name of the setting the measurement switched and { $value } what it was.
recover-cannot-measure = Deze versie van sonostune kan niet meten, dus het kan { $room } niet zelf terugzetten. Vóór de meting was het volume { $volume } en stond { $name } op { $value }. Zet ze terug in de Sonos-app.

# { $volume } is a number. A test without a change, so no setting was switched.
recover-cannot-measure-null = Deze versie van sonostune kan niet meten, dus het kan { $room } niet zelf terugzetten. Vóór de meting was het volume { $volume }. Zet het terug in de Sonos-app.

recover-forget-busy = Een andere sonostune is bezig met { $room }. Stop die eerst en probeer het dan opnieuw.
recover-forget-none = Er is geen notitie voor { $room }. Er valt niets te vergeten.
recover-forget-done = De notitie voor { $room } is verwijderd.
recover-forget-nothing-back = Er is niets teruggezet.
recover-forget-check = Er is niets teruggezet, dus controleer { $room } in de Sonos-app.
# { $held } says what the note held, for example "sub was 4".
recover-held = Daarin stond: { $held }.
recover-held-unreadable = Hij was niet te lezen ({ $why }), dus we weten niet wat erin stond.

# ------------------------------------------------------------------------------------------------
# The window (src/ui/gui).
#
# Most of the window shows its words in capitals, whatever is written here. Write them the way a
# person would say them. A { $name } is a value the program fills in. Names, rooms, commands, file
# names, times and numbers are made by the program and passed in: never change them.
# ------------------------------------------------------------------------------------------------

# --- the start of the window and the screens before the speaker is chosen

## The window

# { $why } is the reason from the computer.
window-cant-open = kon het venster niet openen: { $why }
window-searching = Zoeken naar Sonos-speakers op dit netwerk. Dat duurt een paar seconden.
# Over the rooms the app kept from last time, shown while it searches. Tapping a room uses it at once.
window-searching-kept = Kamers van de vorige keer. Tik op een kamer om meteen te beginnen.
# Under a room kept from last time, while the app checks that the speaker is still there.
window-kept-checking = controleren of hij er nog is
# Said when a kept room did not answer at its old address. { $room } is its name. The search is still going.
window-kept-gone = { $room } antwoordde niet op het oude adres en staat daarom nu niet in deze lijst. Het zoeken gaat nog door.
window-pick-title = welke kamer?
window-pick-hint = sonostune onthoudt je keuze. Je kunt later bovenaan het venster van kamer wisselen.
window-pin = vastzetten
window-pinned = vastgezet
window-pin-tip = Zet deze kamer vast om hem bovenaan de lijst te zetten.
window-pinned-tip = Vastgezette kamers staan bovenaan. Klik om los te maken.
# Same words as window-music-look-again, kept apart so each can be translated for where it sits.
window-look-again = opnieuw zoeken
window-address-prompt = kamernaam of speakeradres, zoals 192.168.1.20
window-connect = verbinden
window-problem-heading-upnp-off = speaker gevonden, UPnP staat uit
window-problem-heading-missing = nog geen speaker
window-lost = We kunnen de speaker nu niet bereiken. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit. We blijven het proberen.
window-worker-gone = Een deel van sonostune werkt niet meer. Sluit dit venster en open het opnieuw.

# Printed in the terminal the window was started from. Ctrl-C is a key to press: keep it as it is.
window-signal-closing = sonostune wordt afgesloten en de speaker wordt teruggezet, een moment
window-signal-waiting = de speaker wordt nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.
window-signal-quit = gestopt zonder de speaker terug te zetten. Controleer hem in de Sonos-app.
# { $why } is the reason from the computer.
window-ctrlc-failed = sonostune: kon Ctrl-C niet instellen ({ $why }). Sluit het venster om de speaker terug te zetten, niet de terminal.

# Printed in the terminal when the window is started with SONOSTUNE_SHOT to save a picture of itself (for checking the layout).
# { $path } is the file it saved. { $width } and { $height } are numbers of pixels.
window-shot-saved = schermafbeelding: { $path } ({ $width }x{ $height })
# { $why } is the reason from the computer.
window-shot-failed = schermafbeelding mislukt: { $why }

# --- closing the window while the speaker is put back

window-closing = Het geluid wordt teruggezet, daarna sluit dit venster. Dat kan een paar seconden duren.
window-check-measuring = Controleer het volume, de geluidsinstellingen en wat er speelde in de Sonos-app.
window-check-sound = Controleer het volume, de bas, de hoge tonen en de andere geluidsinstellingen in de Sonos-app.
window-check-restoring = Controleer de geluidsinstellingen, groepen en wekkers van je kamers in de Sonos-app, want er werd een back-up teruggezet.
window-check-rooms = Controleer in de Sonos-app welke kamers samen spelen en wat elke kamer speelt. Controleer ook het volume.
# A command on other rooms failed after the person chose another room. { $room } is the room it was given in. { $said } is whole sentences saying what went wrong.
window-left-said = Eerder in { $room }: { $said }
# Window: the same for a scene. { $room } is a room name. { $scene } is the name of a scene. { $said } is what it said.
window-left-said-scene = Eerder in { $room }, scene { $scene }: { $said }
window-quit-title = de speaker is nog niet terug
# { $check } is a whole sentence that says what to check by hand: window-check-measuring or window-check-sound.
window-quit-question = Toch sluiten? { $check }
window-keep-waiting = blijf wachten
window-close-anyway = toch sluiten
# Printed in the terminal the window was started from. { $check } is a whole sentence, as above.
window-closed-early = sonostune is gesloten voordat de speaker terug was. { $check }

# --- the top of a room

window-reading-speaker = de speaker wordt uitgelezen
# The phone's button for the list of rooms, next to the name of the room. Short: it is a label.
window-phone-rooms = kamers
# The phone's button from now playing to the sound settings (bass, treble and so on). Short: it is a label.
window-phone-sound = geluid
window-phone-sound-tip = Bas, hoge tonen en de andere geluidsinstellingen van deze kamer.
# The phone's button from the sound settings back to the room. Short: it is a label.
window-phone-back = terug
# The phone's buttons from the room screen to the screens for favourites, the sleep timer, alarms and the queue. Short: they are labels.
window-phone-favourites = favorieten
window-phone-favourites-tip = Speel een van de favorieten af die je in de Sonos-app hebt bewaard.
window-phone-sleep = slaaptimer
window-phone-sleep-tip = Zet de muziek na een tijdje uit.
window-phone-alarms = wekkers
window-phone-alarms-tip = Bekijk wekkers, zet ze aan of uit en voeg er een toe.
window-phone-queue = wachtrij
window-phone-queue-tip = Bekijk de nummers die klaarstaan, speel er een af of haal er een weg.
# The names of the four places in the bar at the bottom of the phone are short labels: playing, sound, sleep, more.
window-phone-playing = afspelen
window-phone-playing-tip = De speler: wat er speelt, het volume en de geluidsprofielen.
window-phone-more = meer
window-phone-more-tip = Kamers, wekkers, favorieten en de rest.
# The hover texts of two rows in the list under "more".
window-phone-rooms-tip = Groepeer kamers, verplaats de muziek, zet overal op pauze, stel het volume per kamer in en wissel van kamer.
window-phone-measure-tip = Meet hoe de kamer klinkt, zet je zitplekken op de kaart en doe de blinde test.
# The way back at the top of a page under "more" and of the queue: the name for a screen reader and the hover text. One message for each page it goes back to.
window-phone-back-to-playing = Terug naar Afspelen
window-phone-back-to-more = Terug naar Meer
# What a screen reader adds to the room's name at the top of the player, which opens the list of rooms.
window-phone-room-open = Tik om van kamer te wisselen of kamers te groeperen.
# The small player above the bar: a tap beside its pause button opens the player. The first is the name for a screen reader, short.
window-mini-open = open de speler
window-mini-open-tip = Ga naar de speler.
# The heading over the fade buttons on the sleep screen.
window-phone-fade = Volume nu langzaam veranderen
# Said on the sleep timer screen when nothing plays any more.
window-phone-sleep-nothing = Er speelt niets, dus er is niets om te stoppen. Start eerst wat muziek en zet dan de timer.
# Said on the sleep timer screen while no timer is set.
window-phone-sleep-none = Er is geen slaaptimer ingesteld. Kies hoe lang de muziek nog moet spelen.
window-phone-sleep-off = Timer uitzetten
# The switch on the phone that fades the music out at the end of the sleep timer (the computer says how long in window-sleep-fade).
window-phone-sleep-fade = Aan het eind langzaam zachter
# Under that switch while it is greyed out because a fade runs or waits.
window-phone-sleep-fade-locked = Het volume wordt nu of straks langzaam aangepast. Stop dat eerst om dit te wijzigen.
# The phone's buttons for the switch of automatic profiles (they change the sound by themselves). Short: they are labels.
window-phone-auto-off = automatische profielen uitzetten
window-phone-auto-on = automatische profielen aanzetten
# { $rooms } is the names of the other rooms as a list, for example "Kitchen and Den" or "Kitchen, Den and Hall".
window-plays-together = speelt samen met { $rooms }
window-leave-group-tip = Weer apart spelen in deze kamer.
window-line-in-tip = Speel een line-in hier af (een kabel die in een speaker zit).

# --- the phone's Rooms page
# The label over the rooms that play together with the room you control.
window-rooms-together = Spelen samen
# The label over the other rooms, shown only when some rooms play together.
window-rooms-others = Andere kamers
# What a room is doing, at the right of its name on the Rooms page. Short: it is a label.
window-rooms-playing = Speelt
window-rooms-paused = Gepauzeerd
window-rooms-quiet = Speelt niets
# A room that does not answer. The other rooms stay usable.
window-rooms-unreachable = Niet bereikbaar
# What the row of the room you control says about it (whole messages, one for each state).
window-rooms-this-playing = Deze kamer, speelt
window-rooms-this-paused = Deze kamer, gepauzeerd
window-rooms-this-quiet = Deze kamer, speelt niets
window-rooms-this-unreachable = Deze kamer, niet bereikbaar
# What a room that plays together with other rooms elsewhere shows. { $rooms } is the names of those rooms as a list, for example "Kitchen and Den".
window-rooms-with = Met { $rooms }
# What a screen reader says for a room that has the same name as another room. { $room } is the name, { $address } the speaker's address.
window-rooms-at = { $room } op { $address }
# What a screen reader says for a room's row. { $room } is its name, { $state } what it is doing (for example "Playing").
window-rooms-row = { $room }, { $state }
# The hint a screen reader adds to a row: the first for another room, the second for the room you control while it has actions, the third while it has none.
window-rooms-row-hint = Tik om deze kamer te bedienen.
window-rooms-row-here-hint = Dit is de kamer die je bedient. Tik om te tonen of te verbergen wat je ermee kunt doen.
window-rooms-row-here-plain = Dit is de kamer die je bedient.
# The text actions of the Rooms page. The ones that end in ... open a list of rooms to pick from.
window-rooms-pause-all = Overal pauzeren
window-rooms-resume-all = Hervat wat ik op pauze zette
# Under Pause everywhere: what it does.
window-rooms-pause-note = Zet elke kamer die speelt op pauze, behalve tv en line-in. Je kunt ze daarna weer starten.
window-rooms-join = Samen spelen met...
window-rooms-leave = Verlaat de groep
# Under Leave the group: what it does to this room.
window-rooms-leave-note = Deze kamer speelt niet meer mee met de andere kamers. Wil je hier weer iets horen, start het dan hier.
window-rooms-move-here = Verplaats de muziek hierheen vanaf...
window-rooms-move-to = Verplaats de muziek naar...
window-rooms-line-in = Line-in...
# What a button of the Rooms page does, said whole: the result and the rooms it is about. { $room } is the room you pick, { $here } the room you control.
window-rooms-do-join = Samen spelen met { $room }
window-rooms-do-move-here = Verplaats de muziek van { $room } naar { $here }
window-rooms-do-move-to = Verplaats de muziek naar { $room }
window-rooms-do-line-in-other = Speel de line-in van { $room } af in { $here }
window-rooms-do-line-in-own = Speel de line-in van { $here } af
# The sentence over the buttons of an action on the Rooms page: what it does, said before you tap.
window-rooms-join-note = Deze kamer speelt mee met de kamer die je kiest. Is deze kamer de soundbar van de tv, dan is de tv stil zolang de kamer met een andere kamer speelt. Verlaat de groep en kies in de Sonos-app de tv om het geluid terug te krijgen.
window-rooms-join-note-plain = Deze kamer speelt mee met de kamer die je kiest.
# One line over the other rooms of the Rooms page: a tap on one controls it.
window-rooms-tap-hint = Tik op een kamer om die te bedienen.
window-rooms-move-here-note = De muziek, de plek daarin en het volume komen hierheen vanuit de kamer die je kiest. Deze kamer kan ze niet overnemen zolang hij iets afspeelt of in een andere groep zit.
window-rooms-move-to-note = De muziek, de plek daarin en het volume gaan naar de kamer die je kiest. Een kamer die iets afspeelt of in een andere groep zit, kan ze niet overnemen.
window-rooms-line-in-note = De line-in speelt in deze kamer en in de kamers die samen met deze kamer spelen. Je kunt een line-in niet pauzeren. Speel iets anders af om hem te stoppen.
# Said once, when two rooms have the same name (their addresses are shown to tell them apart).
window-rooms-twin-note = Twee kamers hebben dezelfde naam. Geef een van de twee in de Sonos-app een andere naam, dan zijn ze makkelijk uit elkaar te houden.
# Said at the top of the Rooms page while the action just tapped runs.
window-rooms-working-pause = Alle kamers worden gepauzeerd...
window-rooms-working-resume = De kamers die op pauze waren gezet, worden weer gestart...
window-rooms-working-join = De kamers worden samengevoegd...
window-rooms-working-leave = De groep wordt verlaten...
window-rooms-working-move = De muziek wordt verplaatst...
window-rooms-working-line-in = De line-in wordt gestart...
# Said under the only room there is, over the action "Look again".
window-rooms-alone = Geen andere kamer gevonden.
# Said over "Look again" when the last look could not read the rooms: the list shown is the one from before.
window-rooms-stale = Het lukte net niet om de kamers op te vragen. De lijst klopt misschien niet meer. Kies 'Opnieuw zoeken'.

window-hud-no-tv-sound = geen geluid van de tv
window-hud-atmos = atmos
window-hud-dolby = dolby
window-hud-pcm = pcm
window-hud-idle = stil
window-hud-signal = signaal
window-hud-playing = speelt
window-hud-paused = gepauzeerd
window-hud-loading = laden
window-hud-stopped = gestopt
# The sound quality line under what plays, for example "FLAC, 16-bit, 44.1 kHz": a file type, then the parts that are known.
# { $bits } is a number of bits, { $khz } thousands of samples a second, { $kbps } thousands of bits a second.
quality-bits = { $bits }-bit
quality-khz = { $khz } kHz
quality-kbps = { $kbps } kbps
window-trueplay-on = trueplay aan
window-trueplay-off = trueplay uit
window-trueplay-not-tuned = kamer niet afgestemd
window-muted = gedempt
window-muted-tip = Tik op gedempt om het geluid weer aan te zetten.
# The same, for a room that plays in a group: the tap turns the sound on in every room of the group.
window-muted-tip-group = Tik op gedempt om het geluid weer aan te zetten in alle kamers van de groep.

# --- volume, sound settings and modes

window-section-volume = volume
window-section-volume-group = volume, hele groep
window-volume-each-room = elke kamer
window-level-all = elke kamer even hard
window-level-all-tip = Zet elke kamer van de groep op het niveau van de schuifbalk hierboven.
window-volume-down = Volume zachter
window-volume-up = Volume harder
# What a screen reader says for the minus and the plus beside a sound slider. { $name } is the name of the setting, for example "bass".
window-slider-lower = { $name } lager
window-slider-higher = { $name } hoger
window-keys-limit = volumetoetsen begrenzen
window-keys-limit-tip = De volumetoetsen van de telefoon zetten het volume niet hoger dan dit niveau. Uit betekent geen grens.
window-keys-at-limit = De volumetoetsen stoppen bij { $limit }. Zet de grens hoger of uit onder de volumeschuif om harder te gaan.
window-volume-this-room-only = Kon niet alle kamers van de groep uitlezen, dus deze schuif stelt alleen deze kamer in. Probeer het zo meteen opnieuw.
window-section-eq = eq
window-eq-flat = 0 = vlak
# The names of the sound settings next to their sliders.
window-setting-sub = sub
window-setting-bass = bas
window-setting-treble = hoge tonen
window-setting-surround = surround
window-setting-height = hoogtegeluid
window-setting-music-surround = surroundniveau voor muziek
window-setting-delay = tv-vertraging
window-setting-crossover = scheidingsfrequentie Hz
# Hover help for two of the sliders.
window-setting-crossover-tip = Geluid onder deze toonhoogte gaat naar de sub.
window-setting-delay-tip = Houdt het geluid iets terug zodat het gelijkloopt met het beeld. 0 is geen vertraging en 5 is het meest.
window-setting-left-rear = afstand links achter
window-setting-right-rear = afstand rechts achter
window-setting-rear-tip = Hoe ver de speaker staat van waar je zit.
window-section-modes = standen
window-mode-loudness = loudness
window-mode-loudness-tip = Voller geluid in bas en hoge tonen bij laag volume.
window-mode-night = nachtgeluid
window-mode-night-tip = Zachte geluiden harder en harde geluiden zachter, voor late avonden.
window-mode-trueplay = trueplay
window-mode-trueplay-tip = De kamerafstemming van Sonos. Zet het uit en aan om te horen wat het doet.
window-mode-speech = spraak
window-mode-speech-tip = Maakt stemmen beter te volgen.
window-mode-surrounds = surrounds
window-mode-surrounds-tip = Zet de surroundspeakers aan of uit.
window-mode-music = muziek achter
window-mode-music-tip = Ambient houdt de surroundspeakers zacht en op de achtergrond als er muziek speelt. Full speelt de muziek achter even hard als voor.
# The two ways the surround speakers play music.
window-music-ambient = ambient
window-music-full = full
# The three distances of a rear speaker from where you sit.
window-distance-far = meer dan 3 m
window-distance-middle = 0,6 tot 3 m
window-distance-near = minder dan 0,6 m
# The strengths of the speech setting, from none to the strongest.
window-speech-off = uit
window-speech-low = laag
window-speech-med = gemiddeld
window-speech-high = hoog
window-speech-max = max

# --- profiles

window-section-profiles = profielen
window-profiles-undo = ongedaan maken zet het geluid terug
window-profiles-name-hint = naam voor het huidige geluid
window-profiles-save = bewaren
window-profile-remove-title = Profiel verwijderen?
# { $name } is the name of a profile you saved.
window-profile-remove-question = { $name } verwijderen? Dit kun je niet terugdraaien.
window-profile-remove-it = Verwijderen
window-profile-keep-it = Houden
# { $name } is one of the four built-in profiles (film, music, late, party).
window-builtin-save-title = { $name } veranderen?
# { $name } is one of the four built-in profiles. Asked before your sound replaces the one it has now.
window-builtin-save-question = { $name } veranderen in het geluid dat je nu hebt? Wat { $name } nu geeft, wordt vervangen. Het origineel kun je later terugzetten.
# { $name } is one of the four built-in profiles. Asked before a shared sound replaces the one it has now.
window-builtin-import-question = { $name } veranderen in het geluid dat je kreeg? Wat { $name } nu geeft, wordt vervangen. Het origineel kun je later terugzetten.
# Shown when a profile was shared (a link or a scan) while the Import box held text the person typed. The typed text stays.
window-import-shared-not-kept = In het vak Importeren staat al tekst die je zelf typte, dus het profiel dat je kreeg is niet bewaard. Maak dat vak leeg en open de link of scan de code opnieuw.
# The answer that goes ahead with the change.
window-builtin-change-it = Veranderen
# { $name } is one of the four built-in profiles.
window-builtin-back-title = { $name } terugzetten?
# { $name } is one of the four built-in profiles. Asked before your own sound is thrown away.
window-builtin-back-question = Jouw eigen geluid wordt verwijderd en komt niet terug.
# The answer that puts the original back.
window-builtin-put-back = Terugzetten
# The heading over the four names you can save the present sound into. Film, music, late and party are the four profiles that come with sonostune.
window-builtin-save-heading = Of verander een van de vier in dit geluid
# Under the name of one of the four profiles that you changed.
window-builtin-changed = jouw eigen geluid
# The button that gives one of the four profiles its original sound back.
window-builtin-original-back = Zet het origineel terug
# { $name } is one of the four built-in profiles. Said to a screen reader and when the pointer rests on the button.
window-builtin-original-back-tip = Zet het originele { $name } terug
# { $name } is the name of a profile you saved. Shown when the pointer rests on its small remove button.
window-profile-remove-tip = Verwijder { $name }
window-phone-your-profiles = Je profielen
window-phone-save-sound = Dit geluid bewaren
window-phone-profile-name-hint = Naam

# --- automatic profiles

window-section-auto = automatische profielen
window-switch-on = aan
window-switch-off = uit
window-auto-switch-tip = Wissel zelf van profiel volgens de regels hieronder. Het geluid van daarvoor komt terug als geen regel past.
window-auto-following = volgt de regels
window-auto-not-switching = wisselt niet
# { $number } is the place of the rule in the list. { $rule } is the rule in words.
window-auto-rule = { $number }. { $rule }
window-auto-remove = verwijderen
window-auto-when = als
# The heading of the form for a new rule on the computer's Automatic tab.
window-auto-new-rule = nieuwe regel
# The label of what a rule does, after "when" and the times: use a profile, join a group, or nothing.
window-auto-then = dan
# What a rule listens to. window-trigger-* are short labels on choice buttons, which show them with the first letter raised, so keep them short.
window-trigger-tv = TV
window-trigger-music = muziek
window-trigger-line-in = line-in
window-trigger-atmos = atmos
window-trigger-surround = surround
window-trigger-stereo = stereo
window-trigger-any = alles
window-auto-between = tussen
window-auto-and = en
window-auto-both-or-empty = (allebei, of laat leeg)
window-auto-use = gebruik
window-auto-join = voeg toe aan de groep van
window-auto-lead = haal deze kamers erbij
# The rooms to type, separated by commas.
window-auto-room-hint = Keuken, Kantoor
window-auto-regroup = zet de kamer terug in de groep waar hij in zat
window-auto-regroup-tip = Sonos haalt een soundbar uit zijn groep als de tv aangaat. Als de tv uit is, gaat de kamer terug in de groep waar hij in zat, op het volume van daarvoor.
window-auto-keep = geen profiel
# The status light and the button lock a rule can set. The choices are leave it, or set it.
window-auto-light = statuslampje
window-auto-lock = aanraakslot
window-auto-leave = laten staan
window-auto-light-on = aan
window-auto-light-off = uit
window-auto-lock-on = aan
window-auto-lock-off = uit
# The row that opens the rarer parts of the form for a new rule on the computer's Automatic tab: the status light, the button lock and the volume ceiling.
window-auto-more = Meer opties
# { $count } is how many of those rarer values are filled in. Shown on the row while it is closed, so a value is never hidden.
window-auto-more-count = Meer opties ({ $count } ingesteld)
window-auto-add = regel toevoegen
window-auto-add-tip = Regels worden van boven naar beneden geprobeerd. De eerste die past, wint.

# --- putting the sound back, and what the window says in its status line

window-putting-back = Het geluid wordt teruggezet...
window-putting-back-before-measuring = Het geluid wordt teruggezet voor het meten...
window-measuring-drop = er wordt nu gemeten; zet het bestand opnieuw neer als het geluid stopt
window-measuring-link = er wordt nu gemeten; speel de link af als het geluid stopt
window-cant-see-rooms = Kon de andere kamers niet vinden. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
window-cant-see-rooms-pause = Kon de andere kamers niet vinden, dus er is niets op pauze gezet. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
window-cant-see-rooms-resume = Kon de andere kamers niet vinden, dus er is niets weer gestart. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
window-sharing = Je nummers worden gedeeld zolang dit venster open is.
# { $name } is the name of a file, a radio stream or a link.
window-playing-name = { $name } wordt afgespeeld

# --- the footer

window-session-title = Onderbreken?
# The button that goes on although what plays can't be put back.
window-session-go-on = doorgaan
window-question-open = Er staat nog een vraag open. Beantwoord die eerst en probeer het daarna opnieuw.
# { $what } is the session-word text and { $room } a room name. Shown in the measure box when what plays can't be put back.
window-measure-session = { $what } speelt in { $room } en sonostune kan het niet terugzetten. Als het wordt onderbroken, start je het zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
window-measure-session-box = Toch doorgaan. Ik start het zelf opnieuw in de app.

window-replace-title = De wachtrij vervangen?
# { $notice } is a whole sentence that says what is replaced, for example "This replaces the queue in Den (12 tracks)."
window-replace-question = { $notice } De wachtrij kan daarna niet worden teruggezet.
window-replace-it = vervangen
window-cancel = annuleren
window-undo = ongedaan maken
window-undo-tip = Zet het geluid van vóór de laatste wijziging terug.
window-play-file = Bestand afspelen
window-play-file-tip = Speel een audiobestand van deze computer af.
# The name of the filter in the box that picks a file: it lists audio files.
window-audio-files = audio
window-play-folder = Map afspelen
window-play-folder-tip = Speel alle nummers in een map af, na elkaar.
window-drop-hint = of zet een bestand, map of afspeellijst hierheen
# Window, More tab: the name over the buttons that play a file, a folder or a link from this computer.
window-more-play = Afspelen vanaf deze computer
# Window, More tab: the name over the button that checks for a new version of sonostune.
window-more-version = Nieuwe versie
window-link-hint = plak een radiostream of audiolink (http:// of https://)
window-play-link = Link afspelen
window-play-link-tip = Speel een webradiostream of een audiolink af op deze speaker. De speaker speelt het af vanaf internet.
window-queue-add-folder = Map aan wachtrij toevoegen
window-queue-add-folder-tip = Zet alle nummers in een map achteraan in de wachtrij van de speaker. Wat nu speelt, gaat door.
window-queue-folder = Wachtrij vervangen door een map
window-queue-folder-tip = Zet alle nummers in een map in de eigen wachtrij van de speaker, zodat de Sonos-app ze toont. De wachtrij die er nu staat verdwijnt, en als er nummers in staan, wordt eerst gevraagd of dat mag.
window-sharing-label = je nummers delen voor de wachtrij: laat dit venster open
window-stop-sharing = Stop met delen
window-stop-sharing-tip = Stop met het delen van je nummers met de speaker. Wat speelt, gaat door, maar de nummers in de wachtrij worden niet afgespeeld.
window-previous-track = Vorig nummer
window-previous-track-tip = Een nummer terug, of naar het begin van dit nummer.
window-next-track = Volgend nummer

# --- the strip with what plays now

window-strip-previous = vorige
window-strip-pause = pauze
window-strip-play = afspelen
window-strip-next = volgende
window-sleep = slaap
# { $time } is the time left, for example "20 min".
window-sleep-left = nog { $time }

# --- favourites

window-section-favourites = favorieten
window-favourites-source = uit de sonos-app
window-favourites-cant-read = kan de favorieten nu niet lezen.
window-try-again = probeer opnieuw
window-favourites-reading = de favorieten worden gelezen
window-play = afspelen
# { $title } is the name of a favourite, a folder, a song or a file.
window-play-tip = Speelt { $title } af op deze speaker.
# { $notice } is a whole sentence that says what is replaced. { $title } is the name of what plays.
window-replace-and-play-question = { $notice } { $title } wordt afgespeeld.
window-replace-and-play = vervangen en afspelen
window-keep-queue = wachtrij houden
# { $count } is a whole number.
window-show-all = alle { $count } tonen
window-reload = opnieuw laden
window-favourites-reload-tip = Leest de favorieten opnieuw van de speaker.

# --- music servers

window-section-music = muziekbibliotheek
window-music-on-network = in Sonos en op je netwerk
window-music-working = bezig
window-music-looking = zoeken naar je muziek
window-music-explain = een muziekserver op je netwerk, zoals een NAS (een opslagkastje) of een computer die zijn muziek deelt, met mediadeling aan. De muziekbibliotheek die je in de Sonos-app hebt ingesteld staat hier ook, als de speaker er een heeft.
window-open = openen
# { $title } is the name of a music server or a folder.
window-open-tip = Kijk in { $title }.
# Same words as window-look-again, kept apart so each can be translated for where it sits.
window-music-look-again = opnieuw zoeken
window-music-look = muziek zoeken
window-music-look-tip = Zoekt op het netwerk. Dat duurt een paar seconden.
window-music-search = zoeken
window-music-search-hint = wat je zoekt
window-music-search-tip = Zoekt in deze lijst naar namen met deze woorden erin.
window-music-back = terug
window-music-servers = bronnen
window-music-reading-folder = de map wordt gelezen
window-music-empty = hier staat niets in
window-add = toevoegen
window-music-add-tip = Zet het achteraan in de wachtrij en laat wat speelt met rust.
# { $count } is a whole number.
window-music-show-more = meer tonen ({ $count } over)
# { $shown } and { $total } are whole numbers.
window-music-showing-first = de eerste { $shown } van { $total } worden getoond.
# { $count } is a whole number of things the server has that sonostune does not show.
window-music-left-out = { $count ->
    [one] { $count } onderdeel is weggelaten: video of foto's.
   *[other] { $count } onderdelen zijn weggelaten: video of foto's.
  }

# --- the queue

# The queue changed in the Sonos app while the window showed it.
window-queue-changed = De wachtrij is veranderd in de Sonos-app. De lijst is nu bijgewerkt. Probeer het opnieuw.
window-queue-cant-read = kan de wachtrij nu niet lezen.
window-queue-reading = de wachtrij wordt gelezen
window-queue-play-tip = Speelt de wachtrij af vanaf dit nummer.
window-queue-up = omhoog
window-queue-up-tip = Zet dit nummer een plek hoger.
window-queue-down = omlaag
window-queue-down-tip = Zet dit nummer een plek lager.
window-queue-remove = verwijderen
window-queue-remove-tip = Haalt dit nummer uit de wachtrij.
window-phone-queue-play-here = Vanaf hier afspelen
window-phone-queue-row-tip = Laat zien wat je met dit nummer kunt doen.
# The question before a track is taken out of the queue. { $track } is the title and artist.
window-queue-remove-title = Dit nummer verwijderen?
window-queue-remove-question = { $track } uit de wachtrij halen?
window-phone-queue-empty = De wachtrij is leeg.
window-phone-queue-empty-hint = Voeg nummers toe in de Sonos-app.
# The empty queue on the computer's Queue tab: where to add songs. More is the last tab.
# { $expert } is a key the program picks: is-on or is-off, for the switch "Expert settings". Keep the keys.
window-queue-empty-hint-desk = { $expert ->
    [is-on] Voeg nummers toe bij Meer: speel een map af of voeg een map toe aan de wachtrij. Of voeg ze toe in de Sonos-app.
   *[is-off] Voeg nummers toe in de Sonos-app. Zet Expertinstellingen onder Meer aan om je eigen bestanden af te spelen.
}
# { $place } is the place of the track in the queue. { $track } is the title and artist.
window-queue-row = { $place }  { $track }
window-queue-reload-tip = Leest de wachtrij opnieuw van de speaker.
window-queue-empty-it-ask = wachtrij leegmaken
window-queue-empty-it = leegmaken
window-queue-keep-it = houden
window-queue-name-hint = naam van de afspeellijst
window-queue-save = bewaren als afspeellijst
window-queue-save-tip = Bewaart de wachtrij als Sonos-afspeellijst.
# { $name } is the name the person typed.
window-queue-name-taken = Er is al een Sonos-afspeellijst die "{ $name }" heet. Bewaren maakt een tweede met dezelfde naam.
window-queue-save-another = nog een bewaren

# --- alarms

window-alarms-cant-read = kan de wekkers nu niet lezen. We blijven het proberen.
window-alarms-reading = de wekkers worden gelezen
window-alarms-none = geen wekkers
window-alarm-turn-off-tip = Zet deze wekker uit.
window-alarm-turn-on-tip = Zet deze wekker aan.
window-alarm-remove = verwijderen
window-alarm-remove-tip = Verwijder deze wekker. Eerst vraagt het nog een keer of je het zeker weet.
# { $plays } says what the alarm plays. { $volume } is a number. { $room } is the name of a room.
window-alarm-plays-volume = { $plays }, volume { $volume }
window-alarm-plays-room = { $plays }, in { $room }
window-alarm-plays-volume-room = { $plays }, volume { $volume }, in { $room }
# { $count } is a whole number of alarms. { $command } is a command to type. Keep it exactly as it is.
window-alarms-unreadable = { $count ->
    [one] { $count } wekker kan hier niet worden getoond, kijk bij { $command } of in de Sonos-app.
   *[other] { $count } wekkers kunnen hier niet worden getoond, kijk bij { $command } of in de Sonos-app.
  }
window-alarm-add = wekker toevoegen
# The first choice in the list of what a new alarm plays. The rest are the names of the speaker's favourites.
window-alarm-music-chime = Sonos-beltoon
window-alarm-add-tip = Voegt een wekker toe in deze kamer, op een rustig volume. Hij speelt de Sonos-beltoon of de favoriet die je koos.
# { $volume } is a number.
window-alarm-footnote = de tijden volgen de eigen klok van de speaker. Nieuwe wekkers spelen de Sonos-beltoon of de favoriet die je kiest, op volume { $volume }.

# --- measuring the room

window-lost-measurement = De meting stopte onverwacht. Controleer het volume en de geluidsinstellingen in de Sonos-app en zet ze terug als ze veranderd zijn. Probeer het daarna opnieuw.
window-measure-stopping = stoppen en je instellingen terugzetten
window-measure-done = gemeten; de speaker staat weer zoals hij stond
window-measure-starting = starten
# { $room } is the name of the room.
window-measure-grouped-now = { $room } zit nu in een groep. Vink het vakje aan om de kamer voor de meting uit de groep te halen en probeer het dan opnieuw.
window-section-measure = meten
window-measure-what-changed = wat Trueplay en de instellingen veranderen
# { $elapsed } and { $total } are numbers of seconds. { $log } is what the measurement is doing now.
window-measuring = meten, { $elapsed } van ongeveer { $total } s: { $log }
# { $n } is the number of this pass of the noise and { $total } how many there are. Said while a measurement runs.
window-measure-stage-noise = ruis afspelen, { $n } van { $total }
# Said while a measurement listens to the quiet room, before any noise.
window-measure-stage-quiet = luisteren naar de stille kamer
# Said while a measurement works out the result, after the noise.
window-measure-stage-analysing = de uitkomst uitrekenen
# Said while a measurement puts the volume, the setting and what played back, however it ended.
window-measure-stage-putting-back = je instellingen terugzetten
# The header over a part that is folded away until someone opens it.
window-details = details
# The hint over the head of a part that folds away. Pressing the head opens it or closes it.
window-fold-tip = Opent of sluit dit onderdeel.
window-measure-stop = stop
window-measure-stop-tip = Stopt de ruis en zet alles terug.
# { $room } is the room's name. { $seconds } is a number of seconds. Shown above the measure button, before anything plays.
window-measure-before-start = Bij het meten klinkt ongeveer { $seconds } seconden lang harde roze ruis in { $room }.
window-measure-start = de kamer meten
window-measure-noise-title = dit maakt lawaai
# { $quiet } and { $noise } are numbers of seconds. { $volume } is the volume the noise plays at.
window-measure-explain = Eerst { $quiet } seconden luisteren naar de stille kamer, daarna ongeveer { $noise } seconden roze ruis (een gelijkmatig gesis) op volume { $volume }. Zet de computer waar je zit. Terwijl de ruis speelt, wordt de instelling die je koos omgeschakeld. Daarna gaan het volume, die instelling en wat er speelde weer terug.

window-measure-pick = meet wat dit verandert

# The label of the first of two values a level is measured at, for example "from -2 to +4".
window-measure-pick-first = van

# The label of the second of two values a level is measured at.
window-measure-pick-second = naar
# { $room } is the name of this room. { $others } is the names of the rooms it plays together with.
window-measure-group-ask = { $room } zit in een groep met { $others } en de ruis zou in al die kamers spelen. De kamer voor de meting uit de groep halen? Na afloop komt hij weer terug in de groep, ook als je stopt. Leidde hij de groep, dan voegen de andere kamers zich weer bij hem, maar de muziek die ze speelden komt misschien niet terug.
window-measure-ungroup-box = ja, haal hem uit de groep en zet hem daarna terug
window-measure-force-box = toch meten
window-measure-play = de ruis afspelen
window-measure-null = test zonder verandering
window-measure-null-tip = Speelt dezelfde ruis, maar verandert niets. Het laat zien vanaf welke frequentie een meting hier te vertrouwen is. Er wordt niets bewaard.
# { $name } is what the microphone is called.
window-measure-mic = Microfoon: { $name }. Een headset insteken of eruit halen verandert dit.
window-measure-explain-phone = Eerst { $quiet } seconden luisteren naar de stille kamer, daarna ongeveer { $noise } seconden roze ruis (een gelijkmatig gesis) op volume { $volume }. Houd de telefoon waar je zit en laat sonostune in beeld: als je het verlaat, stopt de ruis en wordt je speaker teruggezet. Terwijl de ruis speelt, wordt de instelling die je koos omgeschakeld. Daarna gaan het volume, die instelling en wat er speelde weer terug.
window-compare-title = vergelijk de nieuwste met
window-compare-none = geen
window-compare-room-only = de kamer zelf (Trueplay uit)
window-room-intro = In de Sonos-app zie je nooit wat Trueplay verandert. Dit meet het: roze ruis uit de speaker, Trueplay terwijl de ruis speelt aan en uit gezet, en de microfoon van deze computer die vanaf jouw plek luistert.
window-room-intro-phone = In de Sonos-app zie je nooit wat Trueplay verandert. Dit meet het: roze ruis uit de speaker, Trueplay terwijl de ruis speelt aan en uit gezet, en de microfoon van deze telefoon die vanaf jouw plek luistert.
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Shown with the next message.
window-chart-summary = { $bands ->
    [one] { $real } van { $bands } band is echt veranderd. De meetruis is ±{ $noise } dB.
   *[other] { $real } van { $bands } banden zijn echt veranderd. De meetruis is ±{ $noise } dB.
  }
# { $real } and { $bands } are numbers of bands. { $noise } is a number of decibels. Said instead of the previous message when the bands that moved are spread out and no more than luck gives. Shown with the next message.
window-chart-summary-chance = { $bands ->
    [one] Geen duidelijke verandering. { $real } van { $bands } band bewoog met meer dan de meetruis (±{ $noise } dB), en dat is te weinig om toeval uit te sluiten. Meet nog een keer: als dezelfde band weer beweegt, is de verandering echt.
   *[other] Geen duidelijke verandering. { $real } van { $bands } banden bewogen met meer dan de meetruis (±{ $noise } dB), en dat is te weinig om toeval uit te sluiten. Meet nog een keer: als dezelfde banden weer bewegen, is de verandering echt.
  }
# { $pairs } is a whole number of pairs of measurements. { $secs } is a number of seconds. { $volume } is the volume. Shown after the previous message.
window-chart-summary-run = { $pairs ->
    [one] { $pairs } paar van { $secs } s op volume { $volume }.
   *[other] { $pairs } paren van { $secs } s op volume { $volume }.
  }
# { $cut } and { $lift } are numbers of decibels with their sign, for example "-3.2". { $cut_hz } and { $lift_hz } are frequencies, for example "120 Hz".
window-chart-extremes-both = Diepste daling { $cut } dB bij { $cut_hz }, grootste stijging { $lift } dB bij { $lift_hz }.
window-chart-extremes-cut = Diepste daling { $cut } dB bij { $cut_hz }.
window-chart-extremes-lift = Grootste stijging { $lift } dB bij { $lift_hz }.
window-chart-runs = metingen
# { $hz } is a number of hertz, { $khz } a number of kilohertz.
window-hz = { $hz } Hz
window-khz = { $khz } kHz

# --- the charts

# The legend over the chart. The window shows it in capitals.
window-plot-title = Trueplay aan − uit

# The legend over the chart for a setting other than Trueplay. The window shows it in capitals. { $name } is the name of a setting. { $first } and { $second } are the two values.
window-plot-title-change = { $name } { $second } − { $first }
window-plot-noise = □ ruis
window-plot-real = echt
window-plot-compare-title = ouder (grijs) en nieuwste
window-plot-compare-marked = als verschillend aangemerkt
# The unit under the frequency axis.
window-plot-axis-hz = Hz
# { $number } is a number of thousands of hertz, for example 2 for 2000 Hz.
window-plot-tick-k = { $number }k
# What shows when the pointer is on a band. { $hz } is a frequency, { $db } and { $range } are numbers of decibels, { $note } is a key the program picks: real, noise or buried. Keep the keys.
window-plot-readout = { $note ->
    [buried] { $hz }  { $db } dB  ±{ $range }  · verdwenen in kamerruis
    [noise] { $hz }  { $db } dB  ±{ $range }  · binnen de ruis
   *[real] { $hz }  { $db } dB  ±{ $range }
  }
# { $day } is the day of the month, { $month } the name of the month (from window-month), { $time } the time of day, for example "09:40".
window-when = { $day } { $month } { $time }
# { $month } is a key the program picks, from m1 to m12. Keep the keys.
window-month = { $month ->
    [m1] jan
    [m2] feb
    [m3] mrt
    [m4] apr
    [m5] mei
    [m6] jun
    [m7] jul
    [m8] aug
    [m9] sep
    [m10] okt
    [m11] nov
    [m12] dec
   *[other] ?
  }

## Joining lists

# How a list of items is joined. { $head } is the items so far and { $tail } the next one: keep the comma or use your language's separator.
list-comma = { $head }, { $tail }
# Two items in a spoken list, for example "Mon and Fri".
list-and-two = { $first } en { $second }
# The last item of a spoken list of three or more. { $rest } is the items before it, already joined, for example "Mon, Wed" and { $last } is "Fri".
list-and-last = { $rest } en { $last }

## Domain texts: alarms, rules, libraries, tracks, profiles, sleep, sources and settings

# Alarms typed on the command line or in the window (src/domain/alarm.rs).
alarm-volume-zero = Een wekker op volume 0 maakt geen geluid. Gebruik een getal van 1 tot 100.
# { $got } is what was typed.
alarm-volume-range = Het volume van een wekker loopt van 1 tot 100, niet { $got }. Gebruik een getal van 1 tot 100.
# { $text } is what was typed.
alarm-volume-unreadable = Kon "{ $text }" niet lezen als volume. Gebruik een getal van 1 tot 100.
# { $text } is what was typed. The examples are what to type: keep 07:30 and 18:05.
alarm-time-unreadable = Kon "{ $text }" niet lezen als tijd. Gebruik de 24-uursklok, zoals 07:30 of 18:05.
# { $text } is what was typed. once, daily, weekdays, weekends and mon,wed,fri are words the person types: keep them as they are.
alarm-days-unreadable = Kon "{ $text }" niet lezen als dagen. Gebruik once, daily, weekdays, weekends, of dagen zoals mon,wed,fri.
# The days an alarm rings on. Short day names are used in lists, for example "Mon, Wed and Fri".
alarm-days-once = Eenmalig
alarm-days-every-day = Elke dag
alarm-days-weekdays = Ma tot vr
alarm-days-weekends = Za en zo
alarm-days-none = Geen dagen
# { $from } and { $to } are short day names, for example "Mon" and "Fri".
alarm-days-range = { $from } tot { $to }
alarm-day-mon = ma
alarm-day-tue = di
alarm-day-wed = wo
alarm-day-thu = do
alarm-day-fri = vr
alarm-day-sat = za
alarm-day-sun = zo
alarm-days-own-schedule = Volgens zijn eigen schema
# { $what } is the schedule as the speaker writes it.
alarm-days-own-schedule-with = Volgens zijn eigen schema ({ $what })
# What an alarm plays.
alarm-plays-chime = de Sonos-beltoon
alarm-plays-unnamed = iets wat we niet bij naam kennen
alarm-plays-chosen = iets anders dan de beltoon
# What plays while an alarm rings or is snoozed (the speaker holds its chime as an address, which is no text for a person).
now-alarm-chime = De wekker (de Sonos-beltoon)

# Automatic profile rules (src/domain/auto.rs). tv, atmos, surround, stereo, music, line-in and any are words the person types: keep them as they are.
# { $text } is what was typed.
rule-trigger-unknown = '{ $text }' is niets waar een regel naar kan luisteren. Gebruik tv, atmos, surround, stereo, music, line-in of any.
# { $text } is what was typed. 22:00-07:00 is what to type: keep that form.
rule-times-unreadable = Kon de tijden '{ $text }' niet lezen. Schrijf het begin en het eind in 24-uurstijd, zoals 22:00-07:00.
rule-times-same = Het begin en het eind van '{ $text }' zijn dezelfde tijd, dus de regel zou nooit of altijd gelden. Kies twee verschillende tijden.
# Keep "tv 22:00-07:00 Late": it is what to type.
rule-needs-source = Een regel heeft een bron en een profiel nodig, zoals: tv 22:00-07:00 Late
rule-needs-profile = Deze regel heeft geen profiel. Voeg de naam van een profiel toe, zoals: tv 22:00-07:00 Late (sonostune profiles laat ze zien).
# Keep "any 06:55-07:30 +join Kitchen" and "+lead Kitchen, Office": they are what to type.
rule-needs-room = Deze regel heeft geen kamer om bij aan te sluiten. Voeg de naam van een kamer toe, zoals: any 06:55-07:30 +join Kitchen
rule-needs-rooms = Deze regel heeft geen kamers om te groeperen. Voeg de namen toe, gescheiden door komma's, zoals: any 06:55-07:30 +lead Kitchen, Office
# +regroup is what to type. It goes with tv rules only.
rule-regroup-tv-only = +regroup past alleen bij een tv-regel (niet atmos, surround of stereo), omdat het bedoeld is voor de soundbar die Sonos uit zijn groep haalt als de tv aangaat. Gebruik het zo: tv Film +regroup
rule-regroup-last = Zet +regroup aan het eind van de regel, zoals: tv Film +regroup
# +light and +lock are what to type, and so are on and off. { $word } is +light or +lock.
rule-switch-value = Achter { $word } moet on of off staan, zoals: any 22:00-07:00 +light off
rule-extras-twice = { $word } staat twee keer in deze regel. Gebruik elk maar één keer.
rule-extras-last = Zet +light en +lock aan het eind van de regel, na het profiel, zoals: tv Film +light off +lock on
rule-extras-no-group = +light en +lock kunnen niet in dezelfde regel als +join of +lead. Maak er een tweede regel voor, zoals: any 22:00-07:00 +light off
rule-join-tv = Een tv-, atmos-, surround- of stereoregel kan +join niet gebruiken: een kamer die bij een groep komt, verliest het tv-geluid. Gebruik +lead, zodat de andere kamers zich bij deze voegen, zoals: tv +lead Kitchen
rule-no-tv = deze speaker heeft geen tv-ingang
rule-no-line-in = deze speaker heeft geen line-in
# The rule in a sentence. { $trigger } is a key the program picks: tv, atmos, surround, stereo, music, line-in or any. Keep the keys. { $action } is what the rule does, made by the rule-action messages.
rule-says = { $trigger ->
    [tv] als de tv aanstaat: { $action }
    [music] als er muziek speelt: { $action }
    [line-in] als de line-in speelt: { $action }
    [atmos] als de tv Dolby Atmos stuurt: { $action }
    [surround] als de tv surroundgeluid stuurt: { $action }
    [stereo] als de tv stereo stuurt: { $action }
   *[any] altijd: { $action }
  }
# The same with a time window. { $from } and { $to } are times like 22:00 and 07:00.
rule-says-window = { $trigger ->
    [tv] als de tv aanstaat, tussen { $from } en { $to }: { $action }
    [music] als er muziek speelt, tussen { $from } en { $to }: { $action }
    [line-in] als de line-in speelt, tussen { $from } en { $to }: { $action }
    [atmos] als de tv Dolby Atmos stuurt, tussen { $from } en { $to }: { $action }
    [surround] als de tv surroundgeluid stuurt, tussen { $from } en { $to }: { $action }
    [stereo] als de tv stereo stuurt, tussen { $from } en { $to }: { $action }
   *[any] tussen { $from } en { $to }: { $action }
  }
# Why a rule is in charge now. It fills "switched to ... because ...", so it has no full stop. { $trigger } is a key the program picks: keep the keys.
rule-because = { $trigger ->
    [tv] de tv aanstaat
    [music] er muziek speelt
    [line-in] de line-in speelt
    [atmos] de tv Dolby Atmos stuurt
    [surround] de tv surroundgeluid stuurt
    [stereo] de tv stereo stuurt
   *[any] een regel zonder tijd dat zo bepaalt
  }
rule-because-window = { $trigger ->
    [tv] de tv aanstaat, tussen { $from } en { $to }
    [music] er muziek speelt, tussen { $from } en { $to }
    [line-in] de line-in speelt, tussen { $from } en { $to }
    [atmos] de tv Dolby Atmos stuurt, tussen { $from } en { $to }
    [surround] de tv surroundgeluid stuurt, tussen { $from } en { $to }
    [stereo] de tv stereo stuurt, tussen { $from } en { $to }
   *[any] het tussen { $from } en { $to } is
  }
# What a rule does, after "when the TV is on, ...". { $profile } is the name of a profile. { $room } is a room name. { $rooms } is a list of room names.
rule-action-profile = gebruik { $profile }
rule-action-join = sluit aan bij de groep van { $room }
rule-action-lead = leid een groep met { $rooms }
# { $action } is one of the messages above.
rule-action-and-regroup = { $action } en zet de kamer terug in zijn groep als het voorbij is
rule-action-regroup = zet de kamer terug in zijn groep als het voorbij is
# What a rule does with the status light and the button lock, after "when the TV is on, ...".
rule-action-light-on = zet het statuslampje aan
rule-action-light-off = zet het statuslampje uit
rule-action-lock-on = zet het aanraakslot aan
rule-action-lock-off = zet het aanraakslot uit
# What a rule did, after the rule came into charge. Lower case: they are joined into one sentence, and the first letter is made a capital.
rule-did-light-on = het statuslampje aangezet
rule-did-light-off = het statuslampje uitgezet
rule-did-lock-on = het aanraakslot aangezet
rule-did-lock-off = het aanraakslot uitgezet

# Picking a favourite, playlist, server or item by number or name (src/domain/library.rs). { $noun } is a key the program picks: favourite, playlist, server or item. Keep the keys and translate only the text after them.
# { $command } is a command to type, for example sonostune playlists.
library-see-list = Voer { $command } uit om de lijst te zien.
# { $number } is the number that was typed. { $count } is how many there are. { $see } is a whole sentence that says where to look at the list.
pick-no-number = { $noun ->
    [favourite] Er is geen favoriet met nummer { $number }. Je hebt er { $count }. { $see }
    [playlist] Er is geen afspeellijst met nummer { $number }. Je hebt er { $count }. { $see }
    [server] Er is geen server met nummer { $number }. Je hebt er { $count }. { $see }
   *[item] Er is geen onderdeel met nummer { $number }. Je hebt er { $count }. { $see }
  }
# { $see } is a whole sentence that says where to look at the list.
pick-say-which = { $noun ->
    [favourite] Zeg welke favoriet, met zijn nummer of zijn naam. { $see }
    [playlist] Zeg welke afspeellijst, met zijn nummer of zijn naam. { $see }
    [server] Zeg welke server, met zijn nummer of zijn naam. { $see }
   *[item] Zeg welk onderdeel, met zijn nummer of zijn naam. { $see }
  }
# { $query } is what was typed. { $see } is a whole sentence that says where to look at the list.
pick-none-called = { $noun ->
    [favourite] Er is geen favoriet die "{ $query }" heet. { $see }
    [playlist] Er is geen afspeellijst die "{ $query }" heet. { $see }
    [server] Er is geen server die "{ $query }" heet. { $see }
   *[item] Er is geen onderdeel dat "{ $query }" heet. { $see }
  }
# { $names } is a list of entries with their numbers, for example "2) Jazz, 5) Jazz Classics".
pick-several = { $noun ->
    [favourite] Meer dan één favoriet past bij "{ $query }": { $names }. Gebruik het nummer of meer van de naam.
    [playlist] Meer dan één afspeellijst past bij "{ $query }": { $names }. Gebruik het nummer of meer van de naam.
    [server] Meer dan één server past bij "{ $query }": { $names }. Gebruik het nummer of meer van de naam.
   *[item] Meer dan één onderdeel past bij "{ $query }": { $names }. Gebruik het nummer of meer van de naam.
  }
# Nothing in a list of favourites or playlists. { $noun } is a key: favourite or playlist.
pick-empty = { $noun ->
    [favourite] Er zijn nog geen Sonos-favorieten. Voeg er een toe in de Sonos-app en probeer het opnieuw.
   *[playlist] Er zijn nog geen Sonos-afspeellijsten. Voeg er een toe in de Sonos-app en probeer het opnieuw.
  }
pick-empty-here = Hier staat nog niets.
pick-see-back = Voer hetzelfde commando uit zonder dat laatste deel om te zien wat er is.
# Track numbers in the queue (src/domain/playqueue.rs).
# { $text } is what was typed.
track-unreadable = Kon "{ $text }" niet lezen als nummer. Gebruik een getal zoals 3. Voer sonostune queue uit om de nummers te zien.
track-zero = Nummers beginnen bij 1. Voer sonostune queue uit om de nummers te zien.
# { $last } and { $first } are track numbers, written as a range to type, for example 5-3.
track-range-order = Schrijf het bereik van het kleinste naar het grootste getal, zoals { $last }-{ $first }.
track-move-how = Zeg welk nummer waarheen moet, zoals: sonostune queue move 5 to 2
# Songs a music server gave addresses for that we don't send on (src/domain/musicserver.rs). { $count } is a whole number.
musicserver-elsewhere = { $count ->
    [one] { $count } nummer is weggelaten: { $server } gaf de adressen van zijn nummers op een andere machine en die sturen we niet naar de speaker. Controleer de netwerk- of basisadresinstelling van { $server }, zodat dit adres wordt gebruikt: { $host }.
   *[other] { $count } nummers zijn weggelaten: { $server } gaf de adressen van zijn nummers op een andere machine en die sturen we niet naar de speaker. Controleer de netwerk- of basisadresinstelling van { $server }, zodat dit adres wordt gebruikt: { $host }.
  }
# What was left out of a list of music files (src/domain/tracklist.rs). { $count } is a whole number. The pieces are joined by the list-comma message into the next one.
tracklist-missing = { $count } niet gevonden
tracklist-unsupported = { $count } geen muziekbestand
tracklist-unreadable = { $count ->
    [one] { $count } map die niet geopend kon worden
   *[other] { $count } mappen die niet geopend konden worden
  }
tracklist-linked = { $count ->
    [one] { $count } gekoppelde map niet geopend
   *[other] { $count } gekoppelde mappen niet geopend
  }
tracklist-web = { $count ->
    [one] { $count } webadres
   *[other] { $count } webadressen
  }
# { $list } is the pieces above, joined.
tracklist-left-out = Weggelaten: { $list }.
# Built-in profile descriptions (src/domain/profile.rs). { $profile } is a key: film, music, late or party.
profile-about = { $profile ->
    [film] meer sub en hoogtegeluid voor films
    [music] bijna vlak, een beetje sub
    [late] nachtgeluid en duidelijkere spraak, voor late avonden
   *[party] meer sub en bas
  }
# { $name } is the name that was typed.
profile-name-bad = '{ $name }' werkt niet als profielnaam: gebruik maximaal 40 tekens: de letters A tot Z (zonder accenten), cijfers, spaties, - of _. Kies een andere naam.
profile-name-built-in = '{ $name }' is een ingebouwd profiel. Kies een andere naam.
# { $name } is the name that was typed. Windows keeps names like nul, con, aux, prn, com1 and lpt1 for its own use.
profile-name-device = '{ $name }' is een naam die Windows voor zichzelf houdt, dus een nieuw profiel kan zo niet heten. Een profiel met die naam is ook niet naar een Windows-computer mee te nemen. Kies een andere naam.
# Sleep timer (src/domain/sleep.rs). 30m, 1h, 1h30m, 90 and off are what to type: keep them.
# { $text } is what was typed.
sleep-unreadable = Kon "{ $text }" niet lezen als slaaptijd. Gebruik iets als 30m, 1h, 1h30m of 90 (minuten), of typ het woord off om hem te annuleren.
sleep-too-short = Een slaaptimer moet minstens 1 minuut duren. Gebruik iets als 30m, 1h, 1h30m of 90 (minuten), of typ het woord off om hem te annuleren.
sleep-too-long = De langste slaaptimer is 23 uur en 59 minuten. Gebruik iets als 30m, 1h, 1h30m of 90 (minuten), of typ het woord off om hem te annuleren.
# Time left, in short form. { $hours } and { $minutes } are whole numbers.
sleep-left-none = minder dan een minuut
sleep-left-minutes = { $minutes } min
sleep-left-hours = { $hours } u
sleep-left-both = { $hours } u { $minutes } min

# The name of a session another app started on the speaker (src/domain/session.rs). { $app } is a key the program picks: keep the keys.
session-word = { $app ->
    [spotify] Spotify
    [airplay] AirPlay
   *[other] Muziek van een andere app
  }
# The question before something interrupts a session another app started. { $what } is the session-word text and { $room } a room name.
session-ask = { $what } speelt in { $room } en sonostune kan het niet terugzetten. Als het wordt onderbroken, start je het zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker. Doorgaan?
# The same question for moving the music to another room, which may stop it.
session-ask-move = { $what } speelt in { $room }. Verplaatsen kan het laten stoppen, en dan start je het zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker. Doorgaan?
# For a script or a person who can't be asked. { $what } is the session-word text, { $room } a room name and { $flag } a command flag: keep it as it is.
session-refused = { $what } speelt in { $room } en sonostune kan het niet terugzetten, dus er is niets veranderd. Wil je toch doorgaan? Voer dan hetzelfde commando opnieuw uit met { $flag }. Start het daarna zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
# The same for moving the music to another room.
session-refused-move = { $what } speelt in { $room }. Verplaatsen kan het laten stoppen, dus er is niets veranderd. Wil je toch doorgaan? Voer dan hetzelfde commando opnieuw uit met { $flag }. Start het zelf opnieuw in de app als het stopt. Speelt het dan nog niet, kies in die app opnieuw de speaker.
# One room in a list of rooms that play a session. { $what } is the session-word text and { $room } a room name, for example "Spotify in Den".
session-item = { $what } in { $room }
# { $items } is a list of session-item texts joined with "and". { $flag } is a command flag: keep it as it is.
session-refused-many = { $items } kan sonostune niet terugzetten, dus er is niets veranderd. Wil je toch doorgaan? Voer dan hetzelfde commando opnieuw uit met { $flag }. Start ze daarna zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.

# The name of a source of sound (src/domain/now.rs). { $source } is a key the program picks: keep the keys.
source-word = { $source ->
    [tv] tv
    [line-in] line-in
    [queue] wachtrij
    [spotify] Spotify
    [radio] radio
    [file] een bestand van deze computer
    [stream] een internetstream
    [following] een andere kamer
   *[nothing] niets
  }
# The same, for text that says what is playing, with line-in explained.
source-explained = { $source ->
    [line-in] de line-in (een kabel die in de speaker zit)
   *[other] { $label }
  }
# The first line of the now-playing strip when the speaker gave no title. It starts with a capital in English.
source-headline = { $source ->
    [tv] Tv
    [line-in] Line-in
    [queue] Wachtrij
    [spotify] Spotify
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
    [following] Een andere kamer
   *[nothing] Niets
  }
# The name of a setting (src/domain/setting.rs). { $setting } is a key the program picks: keep the keys.
setting-name = { $setting ->
    [vol] volume
    [bass] bas
    [treble] hoge tonen
    [loudness] loudness
    [sub] sub
    [surround] surround
    [height] hoogtegeluid
    [night] nachtgeluid
    [speech] spraakverbetering
    [light] statuslampje
    [lock] aanraakslot
    [trueplay] Trueplay
    [surrounds] surroundspeakers
    [musicmode] muziek achter
    [musicsurround] surroundniveau voor muziek
    [delay] tv-vertraging
    [crossover] scheidingsfrequentie van de sub (Hz)
    [leftrear] afstand links achter
    [rightrear] afstand rechts achter
   *[tvvol] vast tv-volume
  }
# { $name } is the name of a setting. { $min } and { $max } are numbers. { $raw } is what was typed.
setting-level-bad = { $name } wil een getal van { $min } tot { $max }, maar kreeg '{ $raw }'
setting-switch-bad = { $name } is on of off, maar kreeg '{ $raw }'
# off, low, med, high and max are words the person types: keep them.
setting-speech-bad = spraakverbetering is off | low | med | high | max, maar kreeg '{ $raw }'
# ambient and full are words the person types: keep them.
setting-mode-bad = muziek achter is ambient of full, maar kreeg '{ $raw }'
# far, middle and near are words the person types: keep them. { $name } is the name of the setting. { $raw } is what was typed.
setting-distance-bad = { $name } is far (meer dan 3 m), middle (0,6 tot 3 m) of near (minder dan 0,6 m), maar kreeg '{ $raw }'
setting-tvvolume-bad = vast tv-volume wil een getal van 0 tot 100, of off, maar kreeg '{ $raw }'
# A one-line report of a change, for example "sub -> +4". { $name } is the name of a setting and { $value } its new value.
setting-describe = { $name } -> { $value }
setting-needs-sub = er is geen sub aangesloten op deze speaker
setting-needs-surrounds = er zijn geen surroundspeakers aangesloten op deze speaker
setting-needs-height = deze speaker heeft geen hoogtespeakers (die omhoog spelen)
setting-needs-tv = deze speaker heeft geen tv-ingang
setting-needs-amp = Alleen een Sonos Amp heeft deze instelling.
# { $name } is the name of a setting.
setting-not-said = deze speaker gaf geen bruikbare waarde voor { $name }. Probeer het zo meteen opnieuw of gebruik de Sonos-app.
setting-not-tuned = Deze kamer heeft nog geen Trueplay-afstemming. Stem hem eerst af in de Sonos-app (Instellingen > Systeem > de kamer > Trueplay). Voor Trueplay heb je een iPhone of iPad nodig.
# Where the speaker's sound comes from in a note about a run (src/domain/player.rs).
source-queue-label = wachtrij
# A source's name as it reads after a word like "on", "to" or "was playing". { $kind } is a key the program picks (queue, radio or other): keep the keys. { $label } is the plain name. A language that needs an article puts it in the queue and radio parts ("the queue"); the other parts keep { $label }.
source-label-after = { $kind ->
    [queue] de wachtrij
    [radio] de radio
   *[other] { $label }
  }

# A value of a setting, shown to a person. { $value } is a key the program picks: on, off, low, med, high, max, ambient, full, far, middle or near. Keep the keys.
setting-value = { $value ->
    [on] aan
    [low] laag
    [med] gemiddeld
    [high] hoog
    [max] max
    [ambient] ambient
    [full] full
    [far] meer dan 3 m
    [middle] 0,6 tot 3 m
    [near] minder dan 0,6 m
   *[off] uit
  }

## Use cases: automatic profiles and everyday control

# Automatic profiles, the loop that runs them (src/app/auto.rs).
auto-unreachable = Kon de speaker niet bereiken, dus de automatische profielen wachten. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit. We blijven het proberen.
# Said first, then the next message.
auto-rule-gone = Die regel is weg.
auto-no-rule-fits = Geen enkele regel past nog.
auto-off-now = De automatische profielen staan uit.
# { $profile } is the name of a profile. { $why } is the reason.
auto-cant-switch = Kan niet wisselen naar '{ $profile }': { $why } Verwijder die regel of bewaar een profiel met die naam.
auto-cant-hold = Kan niet wisselen naar '{ $profile }': { $why }
auto-switch-failed = Kon niet wisselen naar '{ $profile }': de speaker nam het niet aan. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit.
auto-set-failed = Kon het statuslampje of het aanraakslot niet veranderen: de speaker nam het niet aan. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit.
# { $because } says why, for example "the TV is on, between 22:00 and 07:00".
auto-switched = Uit zichzelf gewisseld naar '{ $profile }' omdat { $because }. Ongedaan maken zet het geluid terug.
# { $list } is what was done, made by the rule-did messages, for example "Turned the status light off and locked the buttons". { $because } is why the rule is in charge, made by the rule-because messages.
auto-set-switches = { $list } omdat { $because }. sonostune deed dit zelf. Ongedaan maken zet het terug.
auto-nothing-to-set = Deze speaker heeft geen statuslampje of aanraakslot dat de regel kan instellen, dus er is niets veranderd.
# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
auto-profile-unused = '{ $profile }' bevat niets meer wat gebruikt wordt, dus de regel wisselde er niet naar: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. Bewaar het profiel opnieuw of verwijder de regel.
# { $profile } is the name of a profile whose settings this speaker does not have.
auto-profile-unsupported = Deze speaker heeft geen van de instellingen in '{ $profile }', dus de regel wisselde er niet naar. Bewaar het profiel opnieuw op deze speaker of verwijder de regel.
# The next two are the reason after "Can't switch to '...':" when a profile is held for a while.
auto-hold-unused = het bevat niets meer wat gebruikt wordt: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. Bewaar het profiel opnieuw en zet het dan voor een tijd aan.
auto-hold-unsupported = deze speaker heeft geen van de instellingen erin. Kies een profiel met instellingen die deze speaker heeft.
# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
auto-add-unused = Die regel kan niet: '{ $profile }' bevat niets meer wat gebruikt wordt, dus wisselen ernaar zou niets doen. Een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. Bewaar het profiel eerst opnieuw, of laat de regel ook iets anders doen, zoals het lampje of het slot.
# { $list } is the names of the settings that could not be set.
auto-couldnt-set = Kon { $list } niet instellen.
# { $why } is the reason from the computer.
auto-note-clear-failed = Kon de notitie over de geluidswissels niet verwijderen ({ $why }). Hij wordt bij de volgende start opnieuw bekeken en vindt dan niets om terug te zetten.
# { $names } is the settings that were not put back, for example "sub and height". { $count } is how many.
auto-no-read = { $count ->
    [one] Kon de speaker niet uitlezen om te controleren wat je zelf veranderde, dus { $names } is niet teruggezet.
   *[other] Kon de speaker niet uitlezen om te controleren wat je zelf veranderde, dus { $names } zijn niet teruggezet.
  }
auto-final-left = { $count ->
    [one] Kon het geluid niet terugzetten: { $names } is niet teruggezet.
   *[other] Kon het geluid niet terugzetten: { $names } zijn niet teruggezet.
  }
auto-keep-trying = Kon { $names } niet terugzetten. We blijven het proberen. Kijk in het venster of met sonostune status en zet ze dan zelf terug.
# { $list } is the settings with the value they had, for example "sub to +4, volume to 20".
auto-set-by-hand = Zet { $list } zelf terug, of voer sonostune undo uit.
# { $name } is the name of a setting, { $value } the value it had.
setting-set-to = { $name } op { $value }
auto-put-back-done = Het geluid is teruggezet zoals het was voor de automatische wissel.
auto-put-back-nothing = De automatische wissel is voorbij. Er was geen notitie van een wijziging, dus er is niets teruggezet en het geluid is zoals het nu is.

# Rules that group rooms (src/app/rulegroup.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
# { $rule } is the rule in a sentence. { $why } is a whole sentence that says what is wrong.
auto-cant-group = Kan niet groeperen voor de regel '{ $rule }': { $why } Wijzig of verwijder die regel.
auto-group-itself = een regel kan { $room } niet met zichzelf groeperen.
# { $wanted } is the name that was typed.
auto-group-several = twee kamers heten '{ $wanted }'. Schrijf het adres of het id van de kamer die je bedoelt.
auto-group-leads = { $room } leidt een eigen groep en verplaatsen zou die kamers meenemen. Haal hem eerst uit zijn groep.
# { $room } and { $other } are room names.
auto-group-taken = { $room } zit in een groep die de regel van { $other } heeft gemaakt, en die is er nog. Twee regels kunnen niet tegelijk dezelfde kamer verplaatsen.
auto-group-busy = Een andere regel was op hetzelfde moment kamers aan het verplaatsen. Deze regel probeert het zo opnieuw.
auto-group-failed = { $room } kon niet worden gegroepeerd: de speaker nam het niet aan. Controleer of de kamers aanstaan en op hetzelfde wifi-netwerk zitten.
# { $because } is why the rule is in charge, made by the rule-because messages.
auto-grouped = Uit zichzelf gegroepeerd: { $room } speelt nu samen met { $rooms } omdat { $because }. Het wordt teruggezet als de regel voorbij is.
auto-group-already = { $room } speelt al samen zoals de regel zegt. Er is niets veranderd.
auto-group-partly = Kon { $rooms } niet in de groep zetten. Ze blijven zoals ze waren.
auto-group-undone = De regel is voorbij: de groep is teruggezet zoals hij daarvoor was.
auto-group-theirs-alone = De groep is met rust gelaten, omdat het sindsdien is veranderd: { $room } speelt nu alleen.
auto-group-theirs = De groep is met rust gelaten, omdat het sindsdien is veranderd: { $room } speelt nu samen met { $rooms }.
# { $hand } is whole sentences that say what to type to put the group back.
auto-group-final-left = Kon de groep voor { $room } niet terugzetten. { $hand }
auto-group-keep-trying = Kon de groep voor { $room } niet terugzetten. We blijven het proberen. Blijft het misgaan, kijk dan in de Sonos-app.
# Putting a room back in the group Sonos took it out of when the TV started. { $level } is the volume.
auto-regroup-theirs = { $room } speelt nu samen met { $rooms }, dus de kamer is niet terug in zijn oude groep gezet.
auto-regrouped-follows = De tv is uit: { $room } is terug bij { $other }, op volume { $level }.
auto-regrouped-leads = De tv is uit: { $room } is terug bij { $rooms }, op volume { $level }.
auto-internal-error = sonostune kreeg een interne fout. Het geluid is teruggezet. Start de automatische profielen opnieuw.
# { $room } is the name of a room.
auto-already-running = Een andere sonostune let al op { $room }: die draait automatische profielen, of het venster ervan houdt een volumegrens aan. Sluit die af en probeer het dan opnieuw.
# { $room } is a room name. { $names } is the settings that were not put back, for example "sub and height". { $count } is how many.
# Said when the loop was stopped while a fade or an announcement still had the room, so nothing was written over it.
auto-lent-left = { $count ->
    [one] Gestopt terwijl een fade of aankondiging { $room } nog bezig hield, dus { $names } is niet teruggezet.
   *[other] Gestopt terwijl een fade of aankondiging { $room } nog bezig hield, dus { $names } zijn niet teruggezet.
  }
# { $room } is a room name. { $names } is the settings that were not put back. { $count } is how many. { $command } is a command to type: keep it exactly as it is.
# Said when the loop was stopped while a fade or an announcement still had the room. The note about the sound is kept.
auto-lent-kept = { $count ->
    [one] Gestopt terwijl een fade of aankondiging { $room } nog bezig hield, dus { $names } is nog niet teruggezet. Het staat in een notitie en gaat terug bij de volgende start van sonostune, of als je { $command } typt.
   *[other] Gestopt terwijl een fade of aankondiging { $room } nog bezig hield, dus { $names } zijn nog niet teruggezet. Ze staan in een notitie en gaan terug bij de volgende start van sonostune, of als je { $command } typt.
  }
# { $room } is a room name. Printed when Ctrl-C is pressed while a fade or an announcement still has the room.
cli-waiting-for-job = Wachten tot de fade of aankondiging in { $room } klaar is. Daarna wordt het geluid teruggezet.
auto-busy-here = Iets anders in sonostune gebruikt deze kamer (een meting, of het terugzetten van het geluid). Wacht even en probeer het opnieuw.
auto-cant-measure = Een andere sonostune is bezig met { $room } (automatische profielen, of een venster dat een volumegrens aanhoudt) en zou het geluid tijdens de meting veranderen. Sluit die af (Ctrl-C daar, of sluit het venster) en meet dan.
# The rules (add, remove, list). { $rule } is the rule in a sentence, made by the rule-says messages.
auto-rule-exists = Die regel bestaat al: { $rule }.
# { $number } is the place of the rule in the list.
auto-rule-added = Regel { $number } toegevoegd: { $rule }. Regels worden in deze volgorde geprobeerd en de eerste die past, wint.
auto-times-both = Vul beide tijden in, zoals 22:00 en 07:00, of laat ze allebei leeg om de regel op elk moment te gebruiken.
# { $options } is the label of the row in the window that holds the rare choices of a rule. { $more } is a key the program picks: keep the keys (is-on when the form has that row, is-off when it has none).
auto-pick-profile = { $more ->
    [is-on] Kies eerst een profiel voor de regel, of kies 'geen profiel' en stel iets in onder '{ $options }'.
   *[is-off] Kies eerst een profiel voor de regel.
}
auto-pick-room = Typ eerst de naam van de kamer. Meer kamers scheid je met komma's, zoals Keuken, Kantoor.
# { $checkbox } is the label of the box in the window. { $options } is the label of the row that holds the rare choices of a rule. { $more } is a key the program picks: keep the keys (is-on when the form has that row, is-off when it has none).
auto-keep-needs-regroup = { $more ->
    [is-on] Een regel zonder profiel moet iets anders doen. Kies een profiel, vink '{ $checkbox }' aan voor een tv-regel, of stel iets in onder '{ $options }'.
   *[is-off] Een regel zonder profiel moet iets anders doen. Kies een profiel of vink '{ $checkbox }' aan voor een tv-regel.
}
# { $service } is a command to type: keep it exactly as it is.
auto-switch-on = De automatische profielen staan aan. De regels wisselen het geluid zolang sonostune open is. Installeer de achtergronddienst met { $service } om ze zonder venster te laten doorgaan.
auto-switch-off = De automatische profielen staan uit. Als een regel het geluid had gewisseld, is het teruggezet.
auto-no-rules = Er zijn geen regels om te verwijderen.
# { $text } is what was typed. { $count } is how many rules there are.
auto-bad-number = '{ $text }' is geen regelnummer. Gebruik een getal van 1 tot { $count }. sonostune auto list laat ze zien.
auto-rule-removed = Regel { $number } verwijderd: { $rule }.
auto-list-line = { $number }. { $rule }
# { $why } says why the speaker can't use the rule, for example "this speaker has no TV input".
auto-list-line-never = { $number }. { $rule } (gaat nooit af: { $why })
# { $line } is the line from the rules file.
auto-unread-line = Kon deze regel in het regelbestand niet lezen, dus hij doet niets: { $line }

# Everyday control: change a setting, undo, profiles, the TV input (src/app/control.rs).
# { $key } is what was typed.
control-no-setting = er is geen instelling die '{ $key }' heet
# { $room } is the name of a room.
control-nothing-to-undo = Er valt voor { $room } nog niets ongedaan te maken. Ongedaan maken zet het geluid van vóór je laatste wijziging terug, dus verander eerst iets.
control-undo-changed-again = Het geluid is hierna nog een keer veranderd. Wil je de laatste wijziging ongedaan maken, gebruik dan Ongedaan maken op het scherm Geluid.
control-undone = het geluid van vóór de laatste wijziging is teruggezet
control-undo-partly = Ongedaan maken lukte maar gedeeltelijk
control-undo-then = Voer sonostune undo opnieuw uit om het nog een keer te proberen.
# { $name } is the name of a profile. { $count } is how many settings were set.
control-profile-applied = { $count ->
    [one] profiel '{ $name }' toegepast ({ $count } instelling)
   *[other] profiel '{ $name }' toegepast ({ $count } instellingen)
  }
control-profile-partly = Profiel '{ $name }' is maar gedeeltelijk toegepast
# { $name } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock.
control-profile-unused = Profiel '{ $name }' bevat niets meer wat gebruikt wordt: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. Er is niets veranderd.
# { $name } is the name of a profile whose settings this speaker does not have.
control-profile-unsupported = Deze speaker heeft geen van de instellingen in profiel '{ $name }'. Er is niets veranderd.
control-profile-then = Voer het opnieuw uit, of voer sonostune undo uit om het geluid terug te zetten.
control-no-profile = er is geen profiel dat '{ $name }' heet (`sonostune profiles` laat ze zien)
control-saved = het huidige geluid is bewaard als '{ $name }'
# { $name } is one of the four built-in profiles (film, music, late, party). { $command } is the command that puts the original back. { $was } is a fixed key: replaced when the profile already had your own sound, first when it did not. Keep the keys.
control-saved-built-in = { $was ->
    [replaced] '{ $name }' heeft nu jouw eigen geluid. Je eerdere geluid is vervangen.
   *[first] '{ $name }' heeft nu jouw eigen geluid.
} Wil je het origineel terug, voer dan { $command } uit.
# { $name } is one of the four built-in profiles. { $button } is the name of a button in the window. { $was } is a fixed key: replaced when the profile already had your own sound, first when it did not. Keep the keys.
control-saved-built-in-window = { $was ->
    [replaced] '{ $name }' heeft nu jouw eigen geluid. Je eerdere geluid is vervangen.
   *[first] '{ $name }' heeft nu jouw eigen geluid.
} Wil je het origineel terug, druk dan op { $button } op de pagina Geluid.
# { $name } is one of the four built-in profiles. Said when your own version was removed. The speaker was not touched.
control-original-back = '{ $name }' heeft weer het originele geluid. Er is niets aan de speaker veranderd.
# { $name } is one of the four built-in profiles that you never changed.
control-already-original = '{ $name }' heeft nog het originele geluid, dus er is niets verwijderd.
# { $name } is the name of a profile. Said when a profile you saved was removed. The speaker was not touched.
control-removed = Het profiel '{ $name }' is verwijderd. Er is niets aan de speaker veranderd.
# { $name } is the name typed. { $saved } is the saved profile with the same letters in another case, spelled as it is saved.
control-remove-other-case = Er is geen bewaard profiel met de naam '{ $name }', maar wel een met de naam '{ $saved }'. Er is niets verwijderd. Typ de naam precies zoals hij is bewaard en probeer het opnieuw.
# { $name } is the name of a profile.
control-remove-no-profile = Er is geen bewaard profiel met de naam '{ $name }', dus er is niets verwijderd. sonostune profiles laat zien welke je hebt bewaard.
# { $number } is the place of an automatic rule in the list. { $rule } says what the rule does.
control-remove-rule = regel { $number } ({ $rule })
# { $name } is the name of a profile. { $count } is how many automatic rules use it. { $rules } lists them, like: rule 2 (...) and rule 5 (...).
control-remove-in-use = { $count ->
    [one] Het profiel '{ $name }' wordt gebruikt door { $rules }, dus het is niet verwijderd. Pas die regel eerst aan of haal hem weg en probeer het dan opnieuw.
   *[other] Het profiel '{ $name }' wordt gebruikt door { $rules }, dus het is niet verwijderd. Pas die regels eerst aan of haal ze weg en probeer het dan opnieuw.
  }
control-no-tv-input = Deze speaker heeft geen tv-ingang, dus er is niets om naar terug te wisselen. Kies met --room een soundbar (bijvoorbeeld een Arc, Beam of Ray), of kies de bron in de Sonos-app.
control-source-tv = bron -> tv
# { $room } is the room name. A speaker without a line-in (a cable socket) has nothing to switch to.
line-in-none = { $room } heeft geen line-in, dus er is niets om naar te wisselen. Kies met --room een speaker die er een heeft (bijvoorbeeld een Five of een Port), of kies de bron in de Sonos-app.
# { $room } is the room that was asked for as the source of the line-in.
line-in-source-none = { $room } heeft geen line-in, dus de line-in ervan kan hier niet spelen. Er is niets veranderd. Kies een kamer die er een heeft.
line-in-cant-check = Kon { $room } niet controleren, dus er is niets veranderd. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
# { $lead } is the room that leads the group. { $command } is a command to type: keep it exactly as it is.
line-in-follows = { $room } speelt samen met { $lead }, dus de bron is die van { $lead }. Er is niets veranderd. Wissel hem daar. Voer uit: { $command }
line-in-follows-unnamed = { $room } speelt samen met een andere kamer, dus de bron is die van die kamer. Er is niets veranderd. Wissel hem in de kamer die de groep leidt.
# { $why } is the reason the speaker gave. It is the last thing in the message.
line-in-refused = { $room } wilde niet wisselen naar de line-in. Als de speaker lang over het antwoord deed, is hij misschien toch gewisseld. Kijk dus naar de kamer voordat je erop vertrouwt. Probeer het opnieuw of kies de bron in de Sonos-app. De speaker zei: { $why }
# The next five say exactly what was put back. { $why } is the reason the speaker gave, and comes last.
line-in-not-started-back = { $room } wisselde naar de line-in maar kon die niet starten. De kamer is teruggezet op wat hij eerder had en staat stil, zoals daarvoor. Controleer of er een kabel in zit en probeer het opnieuw. De speaker zei: { $why }
line-in-not-started-playing = { $room } wisselde naar de line-in maar kon die niet starten. De kamer is teruggezet op wat hij eerder speelde en speelt weer. Controleer of er een kabel in zit en probeer het opnieuw. De speaker zei: { $why }
line-in-not-started-stopped = { $room } wisselde naar de line-in maar kon die niet starten. De kamer is teruggezet op wat hij eerder speelde, maar staat stil. Druk op afspelen, of controleer of er een kabel in zit en probeer het opnieuw. De speaker zei: { $why }
line-in-not-started-track = { $room } wisselde naar de line-in maar kon die niet starten. De kamer is teruggezet op zijn wachtrij, maar niet op het nummer waar hij op stond, en staat stil. Druk op afspelen, of kies het nummer opnieuw. De speaker zei: { $why }
line-in-not-started-stuck = { $room } wisselde naar de line-in maar kon die niet starten. Terugzetten lukte ook niet, dus de kamer staat misschien nog op de line-in. Kies de bron in de Sonos-app. De speaker zei: { $why }
line-in-source = bron -> line-in
# { $room } is the room whose line-in plays.
line-in-source-from = bron -> de line-in van { $room }
# { $name } is the name of a setting and { $why } the reason it could not be set.
control-write-failed = { $name }: { $why }
# { $partly } says what went partly wrong, { $failed } lists the settings that failed and { $then } says what to do.
control-partly = { $partly }: { $failed }. { $then }

## Volume of a group of rooms

# { $volume } is the level, 0 to 100. { $rooms } lists the rooms, for example "Kitchen, Den and Living".
volume-at-key-limit = het volume blijft op { $limit }, het hoogste waar de volumetoetsen het mee naartoe mogen
# Said by the media notification's volume keys when the file that holds the limit for the keys can't be read. Nothing was changed.
keys-limit-unreadable = De volumegrens kon niet worden gelezen, dus de volumetoetsen veranderden niets. Open sonostune en zet de grens uit of stel hem opnieuw in.
# Said by the media notification and the volume keys when another speaker answers at the address of the one you picked.
player-unit-changed = Op dit adres antwoordt nu een andere speaker, dus er is niets verstuurd. Open sonostune en kies je speaker opnieuw.
# Said by the media notification and the volume keys when the window has not picked a speaker yet (for example after an update).
player-unit-unknown = De speler weet nog niet welke speaker de jouwe is, dus er is niets verstuurd. Open sonostune één keer en kies je speaker.
# Said by the volume keys outside the window when the speaker is not playing any more. The keys are the phone's own again.
keys-not-playing = De speaker speelt niet, dus de volumetoetsen veranderden niets. Ze zijn weer die van de telefoon zelf.
volume-still-moving = Het volume wordt nog ingesteld. Wacht even en probeer het opnieuw.
volume-restarted = Bij het veranderen van het volume ging iets mis en het is opnieuw begonnen. Probeer het nog een keer.
volume-stopped = Het veranderen van het volume werkt niet meer. Sluit het venster en open het opnieuw.
volume-group-set = volume -> { $volume } voor de hele groep ({ $rooms }), elke kamer houdt zijn verhouding
volume-level-all-done = volume -> { $volume } in elke kamer van de groep ({ $rooms })
volume-level-all-partly = Niet elke kamer staat al op volume { $volume }
volume-level-all-then = Voer hetzelfde commando opnieuw uit om het nog een keer te proberen, of voer sonostune undo uit om de volumes terug te zetten.
# { $room } is the name of one room.
volume-room-set = volume -> { $volume } alleen in { $room }
volume-undo-room-gone = Een kamer van de groep is niet meer in huis, dus zijn volume is gelaten zoals het is
# { $room } is the name of one room.
volume-undo-room-moved = { $room } zit niet meer in de groep, dus zijn volume is gelaten zoals het is
volume-undo-cant-see-group = Kon nu niet zien welke kamers samen spelen, dus er zijn geen volumes teruggezet. Probeer het zo meteen opnieuw.
# { $rooms } lists the rooms that were put back, for example "Kitchen and Den". What follows is each room that was not, and why.
volume-undo-partly = Ongedaan maken lukte maar gedeeltelijk. Deze kamers zijn teruggezet: { $rooms }. Deze niet
volume-undo-partly-none = Ongedaan maken heeft geen enkele kamer teruggezet. Deze niet
# { $room } is the name of the room undo was run for.
volume-undo-left-group = { $room } speelt niet in de groep waar hij in zat toen het volume veranderde, dus er zijn geen volumes teruggezet. Zet hem eerst terug in die groep, of stel de volumes zelf in.
volume-undo-cant-see-rooms = Kon niet zien welke kamers in huis zijn, dus hun volumes zijn niet teruggezet. Controleer of de speakers aanstaan en voer sonostune undo opnieuw uit.
# { $group } is the level of the whole group. { $rooms } lists each room with its level, for example "Kitchen 10, Den 20".
cli-volume-group = De hele groep staat op { $group }: { $rooms }.

## Domain texts: web links, notes about a run and comparisons

# Web links for radio streams (src/domain/link.rs). http:// and https:// are what to type: keep them. .mp3, .aac and .m3u are file endings: keep them.
link-empty = Plak eerst een link. Die begint met http:// of https://, bijvoorbeeld de streamlink van een radiozender.
link-other-scheme = Alleen weblinks werken hier, links die beginnen met http:// of https://. Kopieer de link van de stream van de website van de zender en probeer het opnieuw.
link-not-a-link = Dat lijkt niet op een weblink. Een link begint met http:// of https://. Kopieer hem van de website van de zender en probeer het opnieuw.
# { $text } is what was typed.
link-incomplete = Die link is niet compleet: { $text }. Kopieer de hele link van de website van de zender, van http:// of https:// tot het eind, en probeer het opnieuw.
link-login = Links met een gebruikersnaam en wachtwoord erin worden niet ondersteund. Zoek de streamlink zonder het inlogdeel en probeer het opnieuw.
link-playlist-empty = Kon geen streamlink vinden in die afspeellijst. Open de afspeellijst in een tekstverwerker, kopieer de eerste link erin die met http:// of https:// begint en speel die af.
link-hls = Die link is een HLS-stream en die kan de speaker niet vanaf een link afspelen. Zoek in plaats daarvan de MP3- of AAC-streamlink van de zender en probeer het opnieuw.
link-playlist-of-playlists = Die afspeellijst verwijst naar een andere afspeellijst. Open die en zoek een link die op .mp3 of .aac eindigt, of de streamlink van de zender.
link-web-page = Die link opent een webpagina, geen geluidsstream. Zoek een link die op .mp3, .aac of .m3u eindigt, of de streamlink van de zender.
# { $kind } is a key the program picks: picture or video. Keep the keys.
link-not-sound = { $kind ->
    [picture] Die link is een afbeelding, geen geluidsstream. Zoek een link die op .mp3, .aac of .m3u eindigt, of de streamlink van de zender.
   *[video] Die link is een video, geen geluidsstream. Zoek een link die op .mp3, .aac of .m3u eindigt, of de streamlink van de zender.
  }
# Why a note about a run that ended halfway can't be used (src/domain/note.rs). Each one ends the sentence "A note about a run ... couldn't be used (...)", so none starts with a capital or ends with a full stop.
# { $key } is the name of a setting.
note-bad-setting = er staat een instelling in die we niet kennen ({ $key })
# { $key } is the name of a setting and { $value } the value written for it.
note-bad-value = er staat een waarde in die nergens op slaat ({ $key }={ $value })
# { $why } is the reason from the computer.
note-not-ours = het is geen notitie die sonostune schreef ({ $why })
# { $version } is a number.
note-other-version = hij komt van een andere versie van sonostune (notitieversie { $version })
note-no-room = er staat niet in voor welke kamer hij is
# { $volume } and { $set_volume } are numbers.
note-bad-volume = er staat een volume in buiten 0 tot 100 ({ $volume } en { $set_volume }), dus hij wordt niet gebruikt

# { $why } says what is wrong with the setting in the note.
note-bad-measured = De instelling die de meting omschakelde, klopt niet ({ $why })

note-no-measured = In de notitie staat niet welke instelling de meting omschakelde, of ze staat er twee keer in.
note-future = hij is gedateerd in de toekomst, dus hij wordt niet gebruikt
# What a note says the speaker had. The pieces are joined by the list-comma message. { $volume } is a number.
note-held-volume = het volume was { $volume }
# { $label } is a source, for example "TV" or a file name.
note-held-source = { $label } speelde
# { $room } is the name of a room.
note-held-follows = hij speelde samen met { $room }
# { $rooms } is a list of room names, for example "Den and Kitchen".
note-held-leads = { $rooms } speelde samen met hem
# Said when a note about a group a rule made is only reported.
note-held-alone = hij speelde alleen
# { $rooms } is a list of room names.
note-held-ruled = een regel had hem gegroepeerd met { $rooms }
# { $name } is the name of a setting and { $value } the value it had.
note-held-setting = { $name } was { $value }
# What changed since a run, said when a note is only reported. { $now } is the volume now, { $used } the volume the run used and { $was } the volume before.
note-theirs-volume = het volume is { $now } (de meting gebruikte { $used }, het was { $was })
# What changed since a run, said when a note is only reported. { $name } is the name of a setting. { $now } is its value now and { $was } what it was before the run.
note-theirs-setting = { $name } is { $now } en was { $was }
note-theirs-group-old = de kamer zit niet in zijn groep, maar de notitie is te oud om er weer bij te komen
# { $rooms } is a list of room names.
note-theirs-grouped = de kamer is nu gegroepeerd met { $rooms }
note-theirs-alone = de kamer speelt nu alleen

# What a comparison of two measurements says (src/domain/compare.rs). One idea per line; the lines are shown one under the other.
compare-wobble-1 = Een band is een stukje van het geluid, van laag naar hoog.
compare-wobble-2 = dB zegt hoe hard: 6 dB is duidelijk hoorbaar.
compare-wobble-3 = Schommeling: hoeveel een meting van zichzelf verschilt als er niets verandert.
compare-wobble-4 = Een band wordt gemarkeerd als hij meer verschilt dan de schommeling van beide metingen samen.
compare-wobble-5 = Een verschil dat kleiner is dan de schommeling kan toch echt zijn.
compare-wobble-6 = Bij zoveel banden kunnen er een of twee bij toeval gemarkeerd zijn.
compare-wobble-7 = Vertrouw een verandering die in drie of meer naburige banden terugkomt, of opnieuw in een nieuwe meting.
compare-wobble-8 = Meet voor een eerlijke vergelijking beide keren vanaf dezelfde plek, met de microfoon op dezelfde plek en hoogte.
compare-which-on = met Trueplay aan (wat je nu hoort)
compare-which-off = met Trueplay uit (de kamer zelf)
compare-no-correction = Er is geen correctie op het totale niveau gedaan: geen enkele band tussen 100 Hz en 10 kHz was te vertrouwen. Als de ene meting over het geheel harder was, kan dat als verandering zichtbaar worden.
# { $db } is a number of decibels. { $how } is a key the program picks: louder or quieter. Keep the keys.
compare-overall = { $how ->
    [louder] Het hele geluid is { $db } dB harder in de tweede. Dat is weggelaten: het komt door het volume of door waar de microfoon stond, niet door de kamer.
   *[quieter] Het hele geluid is { $db } dB zachter in de tweede. Dat is weggelaten: het komt door het volume of door waar de microfoon stond, niet door de kamer.
  }
# { $count } is a whole number of bands. { $db } is a number of decibels.
compare-too-quiet = { $count ->
    [one] { $count } band was te zacht om te beoordelen (minder dan { $db } dB boven de eigen ruis van de kamer).
   *[other] { $count } banden waren te zacht om te beoordelen (minder dan { $db } dB boven de eigen ruis van de kamer).
  }
compare-no-wobble = { $count ->
    [one] { $count } band had in een van de bestanden geen ruiscontrole en kon dus niet meetellen.
   *[other] { $count } banden hadden in een van de bestanden geen ruiscontrole en konden dus niet meetellen.
  }
compare-only-in-one = { $count ->
    [one] { $count } band zat maar in een van de twee bestanden en is weggelaten.
   *[other] { $count } banden zaten maar in een van de twee bestanden en zijn weggelaten.
  }
compare-nothing-in-common = Deze twee metingen hebben geen banden gemeen, dus er valt niets te vergelijken.
compare-old-file = Een van deze bestanden komt van een oudere versie en heeft geen ruiscontrole, dus er kon niets worden beoordeeld. Meet opnieuw om te vergelijken.
compare-all-too-quiet = Er kon niets worden beoordeeld: elke band was te zacht (minder dan { $db } dB boven de eigen ruis van de kamer). Meet opnieuw met de kamer zo stil als je kunt.
# { $judged } and { $bands } are whole numbers of bands.
compare-judged = { $bands ->
    [one] Slechts { $judged } van { $bands } band kon worden beoordeeld.
   *[other] Slechts { $judged } van { $bands } banden konden worden beoordeeld.
  }
compare-no-change = Geen enkele band veranderde genoeg om mee te tellen.
# { $list } is the bands that changed, for example "Bass around 60 Hz is 4 dB louder and Middle around 1 kHz is 2 dB quieter".
compare-changes = { $list }, en geen enkele andere band veranderde genoeg om mee te tellen.
# Said after the changes of a comparison when the bands that changed are spread out, none far beyond the noise, and no more than luck gives.
compare-chance-note = Te weinig banden veranderden om toeval uit te sluiten. Meet nog een keer: als dezelfde banden weer veranderen, is de verandering echt.
# Frequencies. { $value } is a number.
compare-hz = { $value } Hz
compare-khz = { $value } kHz
# One band that changed. { $region } is a key: bass, middle or treble. { $dir } is a key: louder or quieter. Keep the keys. { $hz }, { $from } and { $to } are frequencies made by the messages above. { $size } is a number of decibels.
compare-change-around = { $region ->
     [bass] { $dir ->
        [louder] Bas rond { $hz } is { $size } dB harder
       *[quieter] Bas rond { $hz } is { $size } dB zachter
      }
     [middle] { $dir ->
        [louder] Middentonen rond { $hz } zijn { $size } dB harder
       *[quieter] Middentonen rond { $hz } zijn { $size } dB zachter
      }
   *[treble] { $dir ->
        [louder] Hoge tonen rond { $hz } zijn { $size } dB harder
       *[quieter] Hoge tonen rond { $hz } zijn { $size } dB zachter
      }
  }
compare-change-between = { $region ->
     [bass] { $dir ->
        [louder] Bas van { $from } tot { $to } is { $size } dB harder
       *[quieter] Bas van { $from } tot { $to } is { $size } dB zachter
      }
     [middle] { $dir ->
        [louder] Middentonen van { $from } tot { $to } zijn { $size } dB harder
       *[quieter] Middentonen van { $from } tot { $to } zijn { $size } dB zachter
      }
   *[treble] { $dir ->
        [louder] Hoge tonen van { $from } tot { $to } zijn { $size } dB harder
       *[quieter] Hoge tonen van { $from } tot { $to } zijn { $size } dB zachter
      }
  }

## Use cases: alarms, comparing, groups, rooms, connecting, sleep, playing and the queue

# Alarms (src/app/alarms.rs).
alarm-cant-list = De speaker kon niet zeggen welke wekkers hij heeft. Kijk in de Sonos-app en probeer het opnieuw.
alarm-cant-change = De speaker weigerde die wijziging van de wekker. Kijk in de Sonos-app en probeer het opnieuw.
# Said for an alarm in a room we can't name (switched off, or not on the network right now).
alarm-other-room = een andere kamer
# An alarm in a line. { $time }, { $days } and { $plays } are made by the alarm messages above. { $level } is the volume, a number. { $room } is a room name.
alarm-summary = { $time }, { $days }, { $plays }
alarm-summary-volume = { $time }, { $days }, { $plays } op volume { $level }
alarm-summary-room = { $time }, { $days }, { $plays }, in { $room }
alarm-summary-volume-room = { $time }, { $days }, { $plays } op volume { $level }, in { $room }
# { $summary } is the alarm in a line. { $id } is the number the speaker gave it.
alarm-added = wekker { $id } toegevoegd: { $summary }. Hij staat aan.
alarm-added-no-id = wekker toegevoegd: { $summary }. Hij staat aan.
alarm-stop-hint = Hij gaat maximaal een uur af. Om hem te stoppen, zet je de speaker op pauze of voer je sonostune pause uit.
alarm-once-hint = Hij gaat één keer af. Voeg --days daily of --days mon,wed toe om hem te herhalen.
# { $id } is the number of an alarm. { $time } and { $days } say when it rings. { $on } is a key the program picks: is-on or is-off. Keep the keys.
alarm-already = { $on ->
    [is-on] wekker { $id } ({ $time }, { $days }) staat al aan.
   *[is-off] wekker { $id } ({ $time }, { $days }) staat al uit.
  }
alarm-now = { $on ->
    [is-on] wekker { $id } ({ $time }, { $days }) staat nu aan.
   *[is-off] wekker { $id } ({ $time }, { $days }) staat nu uit.
  }
alarm-removed = wekker { $id } ({ $time }, { $days }) verwijderd
alarm-none = Er is geen wekker { $id }. Voer sonostune alarm list uit om de wekkers te zien.
# Said when the favourites on the speaker changed between showing them and making the alarm.
alarm-favourite-changed = De favorieten op de speaker zijn veranderd. Kies de favoriet opnieuw en voeg dan de wekker toe.
# Comparing two saved measurements (src/app/compare.rs). { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number.
compare-need-two = { $count ->
    [one] { $skips }Er is { $count } opgeslagen Trueplay-meting en vergelijken heeft er twee nodig. Maak er nog een met: sonostune measure
   *[other] { $skips }Er zijn { $count } opgeslagen Trueplay-metingen en vergelijken heeft er twee nodig. Maak er nog een met: sonostune measure
  }

# { $name } is the name of a setting. { $command } is a command to type. Keep it exactly as it is.
compare-only-trueplay = Vergelijken werkt voorlopig alleen met Trueplay-metingen, en een van deze mat { $name }. Geef twee Trueplay-bestanden om te vergelijken, of meet Trueplay opnieuw. Om één meting apart te bekijken, voer je uit: { $command }

# The software version of the speaker was not the same in two measurements. { $before } and { $after } are version names as the speaker gives them: keep them as they are.
compare-software-changed = De software van de speaker is veranderd tussen deze twee metingen, van { $before } naar { $after }. Een deel van het verschil kan door de update komen en niet door de kamer.

# Said in the window when the speaker's software changed since the last measurement. { $before } and { $after } are version names as the speaker gives them: keep them as they are.
update-changed = De software van de speaker is sinds je laatste meting veranderd van { $before } naar { $after }. Klinkt het geluid anders? Meet dan opnieuw en vergelijk. Er speelt niets voordat jij dat zegt.

# Said before a measurement when the speaker's software changed since the last one. { $before } and { $after } are version names as the speaker gives them. { $command } is a command to type. Keep it exactly as it is.
cli-measure-update = De software van de speaker is sinds je laatste meting veranderd van { $before } naar { $after }. Deze meting laat horen hoe het nu klinkt. Wil je zien wat de update veranderde? Voer dan hierna uit: { $command }

# Buttons under the message about a software update. The first opens the measure box (nothing plays yet), the second hides the message for this update.
window-update-measure = opnieuw meten
window-update-dismiss = deze update negeren

# Said under the software update message when the choice "ignore this update" could not be kept, so the message may come back. { $why } is the reason, ending in a full stop or not.
update-dismiss-failed = Kon niet onthouden dat je dit bericht niet wilt zien, dus het kan weer verschijnen. { $why }

# Putting rooms together (src/app/grouping.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
group-say-which = zeg bij welke kamer { $room } moet aansluiten. Kamers: { $rooms }
group-join-itself = { $room } kan niet bij zichzelf aansluiten. Kies een andere kamer, bijvoorbeeld een van: { $rooms }
# { $wanted } is the room name that was typed.
group-no-other-room = er is hier geen kamer die '{ $wanted }' heet, en geen andere kamer om { $room } mee te groeperen. Controleer of de andere speakers aanstaan en op hetzelfde wifi-netwerk zitten.
group-cant-check = Kon niet nagaan hoe { $room } is gegroepeerd. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
group-already = { $room } speelt al samen met { $other }. Er is niets veranderd.
group-no-layout = Kon { $other } niet vinden in de indeling van de kamers. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
# { $why } is the reason from the speaker. { $stands } and { $tv } are whole sentences that follow.
group-join-unsure = Kon niet zeker weten dat { $room } bij { $other } is aangesloten ({ $why }).
group-now-with = { $room } speelt nu samen met { $rooms }.
group-joined = { $room } is aangesloten bij { $other }.
group-tv-gone = Het tv-geluid van { $room } staat uit zolang hij in een groep zit. Om het terug te krijgen, voer je sonostune ungroup uit en daarna sonostune tv.
group-alone = { $room } speelt alleen.
group-is-with = { $room } zit nu in een groep met { $rooms }.
group-check-app = Kijk in de Sonos-app, of voer sonostune ungroup uit.
group-not-grouped = { $room } is niet gegroepeerd met een andere kamer. Er is niets veranderd.
group-leave-unsure = Kon niet zeker weten dat { $room } zijn groep heeft verlaten ({ $why }).
group-now-alone = { $room } speelt nu alleen.
group-still = { $room } speelt nog samen met { $rooms }. Kijk in de Sonos-app, of voer sonostune ungroup opnieuw uit.
group-leave-unchecked = { $room } is gevraagd zijn groep te verlaten, maar we konden het resultaat niet controleren. Kijk in de Sonos-app om het zeker te weten.

# Moving the music to another room (src/app/move_music.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
move-say-which = Zeg naar welke kamer de muziek moet. Kamers: { $rooms }
move-itself = De muziek is al in { $room }. Kies een andere kamer, bijvoorbeeld een van: { $rooms }
# { $wanted } is the room name that was typed.
move-no-other-room = Er is hier geen kamer die '{ $wanted }' heet, en geen andere kamer om de muziek naartoe te verplaatsen. Controleer of de andere speakers aanstaan en op hetzelfde wifi-netwerk zitten.
move-cant-check = Kon niet nagaan hoe { $room } is ingesteld, dus er is niets verplaatst. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
# { $room } is a room that something else is changing right now, for example a measurement or a fade.
move-room-busy = { $room } is nu bezig: een meting, een fade, een aankondiging of automatische profielen gebruiken hem. De muziek is dus niet verplaatst. Wacht tot dat klaar is, of zet de automatische profielen uit, en probeer het dan opnieuw.
# { $room } is a room. { $why } is the reason from the computer, for example "disk full".
move-room-cant-lock = We konden { $room } niet klaarmaken voor de verhuizing ({ $why }), dus de muziek is niet verplaatst. Controleer of de instellingenmap gebruikt kan worden en probeer het opnieuw.
# { $room } is a room that something cut short and left changed. { $command } is a command to type. Keep it exactly as it is.
move-note-pending = Iets wat halverwege stopte, heeft { $room } veranderd achtergelaten, dus de muziek is niet verplaatst. Zet de kamer eerst terug en verplaats dan de muziek. Om de kamer terug te zetten, typ je: { $command }
move-target-cant-check = Kon { $other } niet controleren, dus er is niets verplaatst. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
# { $lead } is the room that leads the group. { $command } is a command to type: keep it exactly as it is.
move-follows = { $room } speelt samen met { $lead }, dus de muziek is die van { $lead }. Er is niets verplaatst. Verplaats hem vanaf daar. Voer uit: { $command }
move-nothing = In { $room } speelt niets, dus er valt niets te verplaatsen. Start eerst muziek en probeer het dan opnieuw.
move-tv = { $room } speelt de tv af en tv-geluid kan niet naar een andere kamer. Er is niets veranderd.
move-line-in = { $room } speelt via zijn line-in en dat geluid kan niet naar een andere kamer. Er is niets veranderd.
# { $command } is a command to type: keep it exactly as it is.
move-target-grouped = { $other } speelt samen met andere kamers, dus de muziek kan er niet heen zonder die groep te verbreken. Er is niets veranderd. Haal { $other } eerst uit zijn groep (in het venster: groep verlaten), of voer uit: { $command }
move-target-busy = In { $other } speelt al iets en de muziek erheen verplaatsen zou dat stoppen. Er is niets veranderd. Luistert daar niemand, zet het daar dan eerst op pauze en probeer het opnieuw.
# { $why } is the reason from the speaker.
move-failed-back = Kon de muziek niet naar { $other } verplaatsen ({ $why }). Beide kamers staan zoals ze stonden.
move-failed-stuck = Kon de muziek niet naar { $other } verplaatsen ({ $why }) en kon de kamers ook niet terugzetten zoals ze stonden. Kijk in de Sonos-app: kijk eerst bij { $other } of hij nog gegroepeerd is met { $room } en hoe hard hij staat, en dan bij { $room }.
# { $other } and { $room } are room names. Said only when we turned { $other } down.
move-turned-down = { $other } is zachter gezet zodat hij niet harder kan zijn dan { $room }.
# { $why } is the reason from the speaker.
move-unknown = { $room } is gevraagd de muziek naar { $other } te verplaatsen, maar de speakers zeiden niet of het gelukt is ({ $why }). Er is niets teruggezet, zodat we het niet erger maken. Kijk in de Sonos-app: kijk eerst bij { $other } of daar de muziek speelt, en dan bij { $room }.
move-layout-odd = de speakers melden een groep die we niet verwachtten
# { $other } is a room name.
move-target-tv = { $other } staat op de tv of een line-in. Aansluiten zou dat geluid weghalen en het komt niet vanzelf terug. Er is niets veranderd. Zet { $other } in de Sonos-app op iets anders en probeer het opnieuw.
# { $why } is the reason from the speaker. { $command } is a command to type: keep it exactly as it is.
move-done-volume = De muziek is van { $room } naar { $other } verplaatst, maar het volume van { $other } veranderde niet ({ $why }). Het speelt op volume { $volume }. Om het in te stellen, voer je uit: { $command }
move-not-confirmed = de speakers hebben de muziek niet verplaatst
# { $volume } is the volume of { $other } now, a number from 0 to 100.
move-done = De muziek is van { $room } naar { $other } verplaatst, op volume { $volume }.
# { $other } is a room name.
move-timed-out = De verplaatsing lukte niet op tijd, dus sonostune heeft de kamers teruggezet. Als de muziek toch is verplaatst, kijk dan eerst bij { $other }.
# { $room } is a room name. Both end the message about the move.
move-quiet = { $room } is stil en speelt nu alleen.
move-quiet-maybe = { $room } hoort stil te zijn en speelt nu alleen. Speelt hij nog, druk daar dan op pauze.
move-done-with = { $rooms } speelt nog samen met { $other }.
# { $room } is a room name. Said when the person stopped the move before anything was changed.
move-stopped-nothing = Je stopte de verplaatsing voordat er iets veranderde. De muziek speelt nog in { $room }.
# { $room } and { $other } are room names. Said when the person stopped the move and both rooms were put back.
move-stopped-back = Je stopte de verplaatsing. De muziek speelt nog in { $room } en { $other } staat weer zoals hij stond.
# Used as the reason in a sentence like "Couldn't move the music to Kitchen (you stopped it)".
move-stop-why = je hebt het gestopt
# Said after a move that finished although the person pressed stop: the music was already on its way.
move-stop-too-late = Je stopte het toen de muziek al onderweg was, dus de verplaatsing is afgemaakt.

# Putting a group back after a measurement (src/app/regroup.rs). { $room } and { $other } are room names. { $rooms } is a list of room names.
regroup-cant-say = Kon niet nagaan hoe { $room } is gegroepeerd, dus we kunnen de groep daarna niet terugzetten. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
# { $why } is the reason from the speaker.
regroup-cant-take-out = Kon { $room } niet uit zijn groep halen ({ $why }). Kijk in de Sonos-app hoe hij is gegroepeerd.
regroup-stayed = hij bleef in de groep
regroup-back-follows = groep teruggezet, { $room } speelt met { $other }
# { $count } is how many rooms are in the list.
regroup-back-leads = { $count ->
    [one] groep teruggezet, { $rooms } speelt met { $room }
   *[other] groep teruggezet, { $rooms } spelen met { $room }
  }
# { $commands } is the commands to type, made by the program: keep them as they are.
regroup-by-hand-follows = Kon { $room } niet terugzetten bij { $other }. Om weer aan te sluiten, voer je uit: { $commands }, of gebruik het menu erbij... in het venster.
regroup-by-hand-leads = Kon { $rooms } niet terugzetten bij { $room }. Om weer aan te sluiten, voer je uit: { $commands }, of gebruik het menu erbij... in het venster.
regroup-join-again = Om weer aan te sluiten, voer je uit: { $commands }

# Playing in a group (src/app/leader.rs). { $rooms } is a list of room names.
# { $what } is a file or a title.
leader-playing-what = { $what } speelt in { $rooms }.
leader-playing = Speelt in { $rooms }.
leader-speaking = Spreekt in { $rooms }.
# { $lead } is the room that leads the group and { $room } the room that was picked.
leader-queue = De wachtrij van { $lead } wordt gebruikt, omdat { $room } samen speelt met { $lead }.
# { $room } is a room name. { $why } is the reason from the speaker.
leader-cant-check = Kon niet nagaan of { $room } samen speelt met een andere kamer: { $why }. Controleer of de speaker aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.
leader-lost = Kon de kamer die de groep van { $room } leidt niet vinden. Controleer of de andere speakers aanstaan en op hetzelfde wifi-netwerk zitten en probeer het opnieuw.
# Pinning rooms (src/app/rooms.rs). Kitchen is an example of a room name that the person types: keep the command as it is.
rooms-pin-which = Zeg welke kamer je wilt vastzetten, bijvoorbeeld: sonostune pin "Kitchen"
rooms-unpin-which = Zeg welke kamer je wilt losmaken, bijvoorbeeld: sonostune unpin "Kitchen"
# { $wanted } is the room name that was typed. { $rooms } is a list of room names.
rooms-no-room = er is hier geen kamer die '{ $wanted }' heet. Kamers: { $rooms }
# One room in a list of rooms to pick from, when another room has the same name. { $room } is the room's name, { $address } its address.
rooms-listed-with-address = { $room } ({ $address })
# Said after a list of rooms when two of them have the same name.
rooms-same-name-note = Twee kamers hebben dezelfde naam. Gebruik het adres van de kamer die je bedoelt.
# { $address } is the address of the speaker.
rooms-cant-pin-address = { $address } heeft een naam die niet kan worden vastgezet. Geef de kamer een andere naam in de Sonos-app en probeer het opnieuw.
rooms-cant-pin = Deze kamer heeft een naam die niet kan worden vastgezet. Geef de kamer een andere naam in de Sonos-app en probeer het opnieuw.
rooms-already-pinned = { $room } is al vastgezet.
rooms-pinned = { $room } is vastgezet. Vastgezette kamers staan bovenaan, in de volgorde waarin je ze vastzette.
rooms-not-pinned-none = '{ $wanted }' is niet vastgezet, en er zijn geen vastgezette kamers. Zet er een vast met: sonostune pin "Kitchen"
rooms-not-pinned = '{ $wanted }' is niet vastgezet. Vastgezette kamers: { $pins }
rooms-unpinned = { $room } is losgemaakt. Hij staat weer tussen de andere kamers, op alfabet.
# Finding the speaker (src/app/connect.rs). { $address } is what the person typed.
connect-not-a-speaker = { $address } antwoordde, maar is geen Sonos-speaker. Controleer het adres in de Sonos-app onder Instellingen > Systeem > Over mijn systeem en probeer het opnieuw.
connect-no-answer = er antwoordde geen Sonos-speaker op { $address }. Controleer of de speaker aanstaat en op hetzelfde netwerk zit als deze computer, en of het adres klopt (de Sonos-app toont het onder Instellingen > Systeem > Over mijn systeem). Probeer het daarna opnieuw. Blijft het misgaan, sta sonostune dan toe in je firewall.
# Added after connect-no-answer on a Mac only, as its own sentences.
connect-no-answer-mac = Controleer ook of sonostune het netwerk mag bekijken: Systeeminstellingen > Privacy en beveiliging > Lokaal netwerk, en zet sonostune aan (of de terminal-app waarmee je het hebt gestart).
# { $count } is how many rooms have the name (two or more). { $name } is the name. { $address } is an address to type after --room.
connect-several = Er zijn { $count } kamers die '{ $name }' heten. Zeg welke je bedoelt met --room <adres of id>, bijvoorbeeld --room { $address }.
# One room in that list. { $address } and { $id } are what to type after --room.
connect-several-line = { $room }  adres { $address }  id { $id }

# The sleep timer (src/app/sleep.rs). { $room } is a room name. { $left } is a time, made by the sleep-left messages.
sleep-refused = De speaker kan geen slaaptimer instellen voor wat nu speelt. Gebruik daarvoor de Sonos-app.
sleep-cant-say = De speaker kon niet zeggen of er een slaaptimer is ingesteld. Kijk in de Sonos-app en probeer het opnieuw.
sleep-set = slaaptimer ingesteld: { $room } stopt over { $left }
sleep-off = slaaptimer uit in { $room }
sleep-status = Nog { $left } op de slaaptimer in { $room }.
sleep-none = Er is geen slaaptimer ingesteld.
# The speaker found, but UPnP is off (src/app/upnp_off.rs). The first sentence is the problem, the rest is what to do. Keep the link as it is.
upnp-off = De speaker is gevonden, maar zijn UPnP-instelling (de instelling waarmee andere apps op je netwerk de speaker mogen bedienen) staat uit, dus sonostune kan hem niet bedienen. Zet hem aan zo: open de Sonos-app, ga naar Account, dan Privacy en beveiliging, zet UPnP aan en probeer het opnieuw. Sonos raadt om veiligheidsredenen aan UPnP uit te laten, dus je kunt hem weer uitzetten als je klaar bent. De pagina over problemen oplossen legt uit wat het doet en wat je opgeeft: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
# Said once in the window when live updates don't work. Not a problem: the window works the same, only a little later.
live-no-updates-mac = Wordt elke 2 seconden bijgewerkt. Wil je wijzigingen meteen zien, sta dan inkomende verbindingen voor sonostune toe in Systeeminstellingen, Netwerk, Firewall.
live-no-updates = Wordt elke 2 seconden bijgewerkt. Een firewall blokkeert misschien updates van de speaker.
# Playing a file or a web link (src/app/play.rs, src/app/web.rs).
play-firewall = De speaker heeft het bestand niet opgevraagd. Een firewall op deze computer blokkeert het misschien. Sta sonostune op een Mac toe onder Systeeminstellingen > Netwerk > Firewall. Kies op Windows Toestaan als Windows erom vraagt, of sta sonostune toe onder Windows-beveiliging > Firewall en netwerkbeveiliging > Een app toestaan via de firewall. Sta op Linux verkeer van je thuisnetwerk toe in je firewall. Probeer het daarna opnieuw.
# { $file } is the path of the file.
play-no-file = kan het bestand { $file } niet vinden. Controleer de spelling, of sleep het bestand naar het terminalvenster om het hele pad te plakken.
# Playing a favourite (src/app/favourites.rs). { $room } is a room name. { $title } is the name of the favourite. { $why } is a whole sentence about what went wrong.
favourite-queue-emptied = De wachtrij in { $room } is leeggemaakt, maar "{ $title }" kwam er niet in: { $why } Speel het opnieuw af om de wachtrij te vullen.
favourite-wont-start = "{ $title }" staat in de wachtrij in { $room }, maar wilde niet starten: { $why } Controleer of de speaker aanstaat en speel het opnieuw af.

# Adding a favourite or a Sonos playlist to the queue (src/app/favourites.rs). { $title } is the name of the favourite. { $flag } is a command flag: keep it exactly as it is.
favourite-cant-queue = "{ $title }" is één stream (een radiozender, een line-in of de tv, bijvoorbeeld) en een stream kan niet in de wachtrij wachten. Er is niets veranderd. Speel hem nu af: laat { $flag } weg.
# { $room } is a room name. { $why } is the reason from the computer.
favourite-cant-see-playing = Kon niet zien wat er in { $room } speelt: { $why }. Er is niets toegevoegd. Controleer of de speaker aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.
# { $room } is a room name. { $title } is the name of the favourite. { $how } is the fixed key command or window. { $flag } is a command flag, only used with command: keep it exactly as it is.
favourite-next-unreadable = Kon niet zien welk nummer in { $room } speelt, dus "{ $title }" is niet direct daarna gezet. Er is niets toegevoegd. { $how ->
    [command] Gebruik { $flag } om het achteraan de wachtrij te zetten.
   *[window] Kies "aan de wachtrij toevoegen" om het achteraan te zetten.
  }
# { $place } is the fixed key next (right after the track that plays now) or end. { $count } is a whole number of tracks. { $first } and { $last } are track numbers in the queue.
favourite-added = "{ $title }" is { $place ->
    [next] in de wachtrij in { $room } gezet, direct na het nummer dat nu speelt
   *[end] achteraan de wachtrij in { $room } gezet
  }: { $count ->
    [one] nummer { $first }
   *[other] { $count } nummers, nummer { $first } tot en met { $last }
  }. Er is niets gestart of gestopt.
# The same when the queue could not be counted again afterwards. { $place } is the fixed key next or end.
favourite-added-uncounted = "{ $title }" is { $place ->
    [next] in de wachtrij in { $room } gezet, direct na het nummer dat nu speelt
   *[end] achteraan de wachtrij in { $room } gezet
  }. De speaker zegt niet hoeveel nummers dat zijn. Er is niets gestart of gestopt.
# Said after favourite-added when "play next" was asked and { $room } isn't playing from its queue.
favourite-added-not-playing = { $room } speelt niet vanuit de wachtrij (radio of de tv, bijvoorbeeld), dus er is geen volgend nummer. Het staat achteraan en wordt pas gespeeld als je de wachtrij afspeelt.
# Said when "play next" was asked and shuffle is on. { $count } is a whole number of tracks. No place is named: the speaker decides where they go.
favourite-added-shuffled = "{ $title }" is in de wachtrij in { $room } gezet: { $count ->
    [one] 1 nummer
   *[other] { $count } nummers
  }. Shuffle staat aan, dus ze kunnen op elk moment komen. Er is niets gestart of gestopt.
# The same when the queue could not be counted again afterwards.
favourite-added-shuffled-uncounted = "{ $title }" is in de wachtrij in { $room } gezet. Shuffle staat aan, dus de nummers kunnen op elk moment komen. De speaker zegt niet hoeveel nummers dat zijn. Er is niets gestart of gestopt.
# { $why } is a whole sentence about what went wrong.
favourite-add-nothing = "{ $title }" kwam niet in de wachtrij in { $room }: { $why } De wachtrij is zoals hij was, dus je kunt het opnieuw proberen.
# { $count } is a whole number of tracks the queue holds more than before.
favourite-add-some = De speaker gaf een foutmelding terwijl "{ $title }" in de wachtrij in { $room } kwam: { $why } De wachtrij bevat nu { $count ->
    [one] één nummer
   *[other] { $count } nummers
  } meer dan eerst. Dat kan alles van "{ $title }" zijn of maar een deel. Bekijk de wachtrij voordat je het opnieuw probeert, zodat het niet twee keer wordt toegevoegd.
favourite-add-unsure = Kan niet zien of "{ $title }" in de wachtrij in { $room } is gekomen: { $why } Bekijk de wachtrij voordat je het opnieuw probeert, zodat het niet twee keer wordt toegevoegd.
# { $count } is the whole number of tracks the queue holds now.
favourite-add-unseen = De speaker zei ja, maar de wachtrij in { $room } bevat nog steeds { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  }, dus "{ $title }" is er misschien niet in gekomen. Een lijst van een muziekdienst kan even duren voor hij zichtbaar is. Bekijk de wachtrij voordat je het opnieuw probeert, zodat het niet twee keer wordt toegevoegd.

# A number of tracks. { $count } is a whole number.
track-count = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  }
# What a track is called when it has no title.
track-no-title = (geen titel)
# Editing the speaker's queue (src/app/queue_edit.rs). { $room } is a room name. { $count } is a whole number of tracks.
queue-changed = De wachtrij is veranderd in de Sonos-app. Voer sonostune queue uit om opnieuw te kijken en probeer het dan nog eens.
queue-no-version = De speaker zegt niet welke versie van zijn wachtrij dit is, dus sonostune kan niet nagaan of de wachtrij niet is veranderd. Maak deze wijziging in de Sonos-app.
# Used by the alarm, sleep timer and queue messages.
speaker-no-wifi = Kon de speaker niet bereiken. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.
queue-is-empty = De wachtrij in { $room } is leeg. Zet er eerst nummers in.
# { $number } is a track number.
queue-no-track = { $count ->
    [one] Er is geen nummer { $number } in de wachtrij in { $room }. Er staat { $count } nummer in. Kijk in de wachtrij voor de nummers.
   *[other] Er is geen nummer { $number } in de wachtrij in { $room }. Er staan { $count } nummers in. Kijk in de wachtrij voor de nummers.
  }
# { $number } is a track number. { $title } is the track's name.
queue-track-named = nummer { $number } ("{ $title }")
# { $got } and { $total } are whole numbers of tracks.
queue-read-partial = { $total ->
    [one] Kon niet de hele wachtrij in { $room } lezen: { $got } van { $total } nummer gekregen. Probeer het opnieuw.
   *[other] Kon niet de hele wachtrij in { $room } lezen: { $got } van { $total } nummers gekregen. Probeer het opnieuw.
  }
# { $track } is a track, made by queue-track-named.
queue-playing = { $track } uit de wachtrij in { $room } wordt afgespeeld.
queue-removed-one = { $track } is uit de wachtrij in { $room } gehaald.
# { $first } and { $last } are track numbers.
queue-removed-many = { $count ->
    [one] Nummers { $first } tot { $last } ({ $count } nummer) zijn uit de wachtrij in { $room } gehaald.
   *[other] Nummers { $first } tot { $last } ({ $count } nummers) zijn uit de wachtrij in { $room } gehaald.
  }
# { $from } and { $to } are places in the queue.
queue-already-there = Nummer { $from } staat al op plek { $to }. Er is niets veranderd.
queue-moved = { $track } is verplaatst naar plek { $to } in de wachtrij in { $room }.
queue-ask-remove-one = Dit haalt { $track } uit de wachtrij in { $room }.
queue-ask-remove-many = { $count ->
    [one] Dit haalt { $count } nummer uit de wachtrij in { $room }:
   *[other] Dit haalt { $count } nummers uit de wachtrij in { $room }:
  }
# { $number } is a track number, { $title } its name. The tracks are listed under the line above.
queue-ask-line = { $number }  { $title }
# { $count } is a whole number of tracks not listed.
queue-ask-more = en nog { $count }
queue-ask-no-undo = Ze kunnen niet worden teruggezet.
# What to type is y for yes and N for no: keep [y/N] as it is.
queue-go-on = Doorgaan? [y/N]
queue-ask-move = Dit verplaatst { $track } naar plek { $to } in de wachtrij in { $room }.
# { $number } is a track number, { $title } the track's name and { $said } what the person said it was.
queue-expect = Nummer { $number } is "{ $title }", niet "{ $said }", dus er is niets veranderd. Voer sonostune queue uit om opnieuw te kijken.
queue-ask-empty = { $count ->
    [one] Dit maakt de wachtrij in { $room } leeg ({ $count } nummer). Het kan niet worden teruggezet.
   *[other] Dit maakt de wachtrij in { $room } leeg ({ $count } nummers). Het kan niet worden teruggezet.
  }
queue-emptied = De wachtrij in { $room } is leeggemaakt.
queue-name-needed = Geef de afspeellijst een naam.
queue-save-empty = De wachtrij in { $room } is leeg, dus er valt niets te bewaren. Zet er eerst nummers in.
# { $name } is the name of the new playlist.
queue-saved = { $count ->
    [one] De wachtrij in { $room } ({ $count } nummer) is bewaard als Sonos-afspeellijst "{ $name }". Je ziet hem bij de andere afspeellijsten in de Sonos-app.
   *[other] De wachtrij in { $room } ({ $count } nummers) is bewaard als Sonos-afspeellijst "{ $name }". Je ziet hem bij de andere afspeellijsten in de Sonos-app.
  }

## Measuring

# Measuring what Trueplay changed (src/app/measure.rs).
measure-stopped = Gestopt voor het einde, dus er is niets bewaard. Meet opnieuw wanneer je wilt.
# { $min } and { $max } are whole numbers of rounds.
measure-bad-pairs = Meet { $min } tot { $max } rondes, elk met de instelling op de ene waarde en dan op de andere. De uitkomst vergelijkt de rondes met elkaar om te weten hoeveel je ervan kunt vertrouwen. Kies een getal in dat bereik en probeer het opnieuw.
# { $min } and { $max } are numbers of seconds.
measure-bad-secs = Elke ronde moet { $min } tot { $max } seconden duren om betrouwbaar te meten. Kies een tijd in dat bereik en probeer het opnieuw.
measure-bad-waits = De wachttijden moeten getallen zijn van 0 tot { $max } seconden. Kies waarden in dat bereik en probeer het opnieuw.

# { $name } is the name of a setting. { $list } is a list of the words you type for the settings that can be measured. Keep the words.
measure-not-measurable = { $name } kan niet worden gemeten. Deze wel: { $list }. Kies er een met --setting en probeer het opnieuw.

# { $name } is the name of a setting that is on or off.
measure-values-for-switch = { $name } is aan of uit, dus er zijn geen twee waarden om te geven. Laat --values weg en probeer het opnieuw.

# { $name } is a setting with levels. { $min } and { $max } are its lowest and highest level. { $example } is two numbers with a comma, to copy.
measure-values-needed = { $name } loopt van { $min } tot { $max }. Geef de twee waarden om te vergelijken met --values, bijvoorbeeld --values { $example }. Probeer het daarna opnieuw.

# { $raw } is what was typed. { $example } is two numbers with a comma, to copy.
measure-values-two = --values wil twee getallen met een komma ertussen, bijvoorbeeld --values { $example }. We kregen '{ $raw }'. Probeer het opnieuw.

# { $name } is the name of a setting. { $value } is the value that was given. { $min } and { $max } are the lowest and highest level.
measure-value-range = { $name } loopt van { $min } tot { $max } en { $value } valt daarbuiten. Kies waarden in dat bereik en probeer het opnieuw.

# { $name } is the name of a setting. { $value } is the value both times.
measure-values-same = De twee waarden zijn gelijk ({ $value }), dus { $name } zou niets veranderen. Geef twee verschillende waarden en probeer het opnieuw.

# { $name } is the name of a setting.
measure-values-mixed-up = De twee waarden voor { $name } passen er niet bij. Kies andere waarden en probeer het opnieuw.

# { $name } is the name of a setting. { $why } says what the speaker lacks, for example "this speaker has no sub connected".
measure-setting-missing = Kan { $name } niet meten: { $why }. Kies een andere instelling en probeer het opnieuw.

# { $name } is the name of a setting.
measure-cant-read-setting = We konden niet lezen wat { $name } nu is, dus we konden het daarna niet terugzetten, en er is niets veranderd. Probeer het zo meteen opnieuw, of controleer de speaker in de Sonos-app.

# { $room } is a room name.
measure-cant-read-source = We kunnen niet lezen wat { $room } afspeelt, dus we beginnen niet. Er is niets veranderd en er is geen geluid gemaakt. Controleer of de speaker aan staat en op dit netwerk zit, en probeer het opnieuw.
# { $room } is a room name. { $names } is a list of room names.
measure-grouped = { $room } is gegroepeerd met { $names }. Voeg --ungroup toe om de kamer voor de meting uit de groep te halen en erna terug te zetten, of voer eerst sonostune ungroup uit. Probeer het daarna opnieuw.
# { $command } is the command that turns the sound back on.
measure-muted = De speaker is gedempt. Tik in het venster op gedempt om het geluid weer aan te zetten, of voer { $command } uit, en probeer het opnieuw.
# Said on the phone, which has no command line.
measure-muted-phone = De speaker is gedempt. Tik op gedempt om het geluid weer aan te zetten en probeer het opnieuw.
# { $format } is the name of the sound format the TV sends.
measure-tv-sending = De tv stuurt geluid ({ $format }). Zet de tv uit of op pauze, zodat we alleen onze testruis meten.
# { $now } is what plays.
measure-playing = Er speelt iets ({ $now }). Zet het op pauze en probeer het opnieuw.
# { $said } is a message about the speaker not being back.
measure-pending = { $said } Los dat eerst op en meet dan opnieuw.
measure-cant-check-group = Kon niet nagaan of { $room } met andere kamers is gegroepeerd. Controleer het netwerk en probeer het opnieuw.
measure-internal-group = sonostune kreeg een interne fout bij het uit de groep halen van de kamer
measure-internal = sonostune kreeg een interne fout tijdens de meting
measure-in-group = { $room } zit in zijn groep.
# { $label } is what played before, for example "TV" or a file name. { $kind } is a key the program picks (session, queue or other): keep the keys.
measure-not-back-source = { $kind ->
    [queue] De wachtrij is niet teruggezet. Kies hem weer in de Sonos-app.
    [session] De speaker staat niet terug op { $label }. Start het zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
   *[other] De speaker staat niet terug op { $label }. Zet hem terug in de Sonos-app.
  }

# { $label } is what played before, for example "TV" or a file name. { $kind } is a key the program picks (session, queue or other): keep the keys.
measure-still-noise = { $kind ->
    [queue] De speaker staat nog op de testruis. Kies de wachtrij weer in de Sonos-app.
    [session] De speaker staat nog op de testruis. Start { $label } zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
   *[other] De speaker staat nog op de testruis. Zet hem in de Sonos-app terug op { $label }.
  }
# { $name } is the name of a setting. { $got } is how it is now and { $want } how it was.
measure-setting-differs = De instelling { $name } staat op { $got } en stond op { $want }. Zet hem terug op { $want }.
measure-volume-differs = Het volume is { $got } en was { $want }. Zet het terug op { $want }.
# { $name } is the name of the setting the measurement switched.
measure-cant-read-after = We konden de speaker daarna niet uitlezen, dus we weten niet of het volume en { $name } terug zijn. Controleer ze in de Sonos-app.

# { $name } is the name of the setting the measurement switched.
measure-cant-read-setting-after = We konden { $name } daarna niet lezen, dus we weten niet of het terug is. Controleer het in de Sonos-app.
# { $fixes } is what to do, one or more whole sentences.
measure-saved-speaker = De meting is bewaard, maar de speaker staat niet terug zoals hij stond. { $fixes }
measure-saved-group = De meting is bewaard, maar de groep is niet teruggezet. { $fixes }
measure-done-speaker = De meting is klaar, maar de speaker staat niet terug zoals hij stond. { $fixes }
measure-done-group = De meting is klaar, maar de groep is niet teruggezet. { $fixes }
# { $why } is a whole sentence saying what went wrong with the measurement.
measure-also-speaker = { $why } Bovendien staat de speaker niet terug zoals hij stond. { $fixes }
measure-only-group = { $why } { $fixes }
measure-no-start = De speaker is de testruis nooit gaan afspelen. Controleer of hij aanstaat en op hetzelfde netwerk zit als dit apparaat, en of je firewall sonostune bestanden laat delen. Probeer het daarna opnieuw.
measure-cant-reach = De speaker heeft de testruis nooit opgevraagd, dus hij kan dit apparaat niet bereiken. Dat gebeurt vaak op een gastnetwerk, of als de router apparaten van elkaar gescheiden houdt (zoek naar "client isolation" of "AP isolation" in de instellingen). Maak verbinding met hetzelfde wifi-netwerk als de speaker, zet die instelling uit als hij er is en probeer het opnieuw.
measure-shown-same = zoals het is
# { $from } and { $to } are numbers of hertz: the ends of the trusted stretch. { $db } is the largest difference between repeats over it, in decibels.
measure-null-trusted = Er is niets veranderd en de rondes herhaalden zich gestaag van { $from } Hz tot { $to } Hz, binnen { $db } dB. In een echte meting kun je een verandering van meer dan dat tussen die twee frequenties vertrouwen. Daarbuiten zijn deze microfoon en deze kamer te rumoerig om het te zeggen. Je apparaat kan sommige veranderingen ook uitvlakken voordat sonostune ze hoort, dus een kleine verandering kan onopgemerkt blijven.
measure-null-none = De rondes kwamen nergens genoeg overeen om een uitkomst te vertrouwen. Zet de microfoon waar je zit, maak de kamer stiller en probeer het opnieuw.

## Adapters: files, network, microphone, speaker, music servers and web

store-no-folder = sonostune kan je thuismap niet vinden en heeft dus geen plek om zijn instellingen te bewaren. Zet de omgevingsvariabele SONOSTUNE_CONFIG op een map waarin je kunt schrijven en probeer het opnieuw.

# { $folder } is the path of a folder. { $why } is the reason from the computer.
store-cant-create-folder = kan de instellingenmap { $folder } niet maken: { $why }

# { $file } and { $folder } are paths. { $why } is the reason from the computer.
store-cant-save = kan { $file } niet opslaan: { $why }. Controleer of je in { $folder } kunt schrijven en of de schijf niet vol is en probeer het opnieuw.

# { $file } is a path. { $why } is the reason from the computer.
store-undo-unreadable = Het bewaarde geluid om naar terug te gaan, is niet te lezen ({ $file }: { $why }). Verwijder dat bestand en verander daarna een instelling om een nieuwe stap om ongedaan te maken te beginnen.

store-too-many-tunings = er zijn te veel afstemmingsbestanden van dezelfde seconde. Wacht even en probeer het opnieuw.

# { $file } is a file name or path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-read = kan { $file } niet lezen: { $why }. Controleer de bestandsnaam ({ $command } toont de map).

# { $file } is a file name or path. { $size } is a number of bytes. { $command } is a command to type. Keep it exactly as it is.
store-tuning-too-big = { $file } is te groot voor een bewaarde afstemming ({ $size } bytes). Kies een bestand dat is gemaakt met { $command }.

# { $file } is a file name or path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-read-pick = kan { $file } niet lezen: { $why }. Kies een bestand dat is gemaakt met { $command }.

# { $file } is a file name or path. { $why } is a sentence saying what is wrong with the file. { $command } is a command to type. Keep it exactly as it is.
store-tuning-cant-use = kan { $file } niet gebruiken: { $why } Kies een bestand dat is gemaakt met { $command }.

# { $name } is the name of a profile. { $file } is a path. { $why } is the reason from the computer.
store-profile-cant-read = kan het profiel '{ $name }' niet lezen ({ $file }: { $why }). Controleer of je dat bestand kunt lezen en probeer het opnieuw.
# { $name } is one of the four built-in profiles. { $file } is a path. { $remove } and { $save } are commands.
store-own-damaged = Je eigen geluid voor '{ $name }' kan niet worden gelezen ({ $file }). Zet het origineel terug met { $remove }, of bewaar je geluid opnieuw met { $save }.
# { $name } is one of the four built-in profiles. { $button } is the name of a button on the Sound page. Said in the window and on the phone.
store-own-damaged-window = Je eigen geluid voor '{ $name }' kan niet worden gelezen. Druk op de pagina Geluid op { $button }, of bewaar je geluid opnieuw.

# { $name } is the name of a profile. { $file } is a path. { $why } is the reason from the computer.
store-profile-cant-remove = kan het profiel '{ $name }' niet verwijderen ({ $file }: { $why }). Controleer of sonostune dat bestand mag aanpassen en probeer het opnieuw.

# { $file } is a path. { $why } is the reason from the computer.
store-cant-read-file = kan { $file } niet lezen: { $why }. Controleer of je dat bestand kunt lezen en probeer het opnieuw.

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-pins-cant-read = kan { $file } niet lezen ({ $why }). Vastgezette kamers worden nu overgeslagen. Verwijder dat bestand om je kamers opnieuw vast te zetten, of repareer het: het is een gewoon tekstbestand met één kamernaam per regel.

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-not-found = het bestand of de map is er niet

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-permission = deze computer laat sonostune er niet bij

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-disk-full = de schijf is vol

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-busy = een ander programma gebruikt het

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-slow = het duurde te lang

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-refused = het weigerde de verbinding

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-way = het staat uit, of is niet te bereiken vanaf dit netwerk

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-no-network = deze computer zit niet op dat netwerk

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-cut-off = de verbinding werd verbroken

# A short reason, used inside other messages. Said when the computer's own reason is a common one.
io-reason-port-taken = een ander programma gebruikt de poort

# A short reason, used inside other messages.
store-reason-too-big = het is te groot

# A short reason, used inside other messages. { $size } is a number of bytes.
store-reason-too-big-size = het is te groot ({ $size } bytes)

# { $file } is a path. { $size } is a number of bytes. Said when a file of ours has grown far past anything we wrote.
store-file-too-big = { $file } is te groot ({ $size } bytes), dus het is niet gelezen. Verplaats het naar een andere plek of verwijder het en probeer het opnieuw.

# A short reason, used inside other messages.
store-reason-not-text = het is geen tekst

# A short reason, used inside other messages.
store-reason-other-room = het is voor een andere kamer

# A short reason, used inside other messages. Another sonostune held the list for too long.
store-reason-list-busy = een andere sonostune gebruikte de lijst

# A short reason, used inside other messages. { $room } is the name of a room.
store-reason-bad-address = er staat een kamer in ({ $room }) op een adres dat niet op dit netwerk zit

# { $file } is a path. { $why } is a short reason, for example "it is not text".
store-note-unusable = de notitie in { $file } is niet bruikbaar: { $why }

store-note-too-big = de notitie over wat er veranderd is, is te groot om te bewaren

# { $file } is a path. { $why } is the reason from the computer.
store-cant-remove = kan { $file } niet verwijderen: { $why }

# { $file } is a file name. { $why } is the sentence saying what is wrong with it.
store-skipped = { $file } overgeslagen: { $why }

# { $file } is a path. { $command1 } and { $command2 } are commands to type. Keep them exactly as they are.
csv-not-a-file = { $file } is geen bestand. Kies een meetbestand ({ $command1 } toont de map), of meet met: { $command2 }

# { $file } is a path. { $why } is the reason from the computer. { $command } is a command to type. Keep it exactly as it is.
csv-cant-read = kan de meting { $file } niet lezen: { $why }. Controleer de bestandsnaam ({ $command } toont de map) en probeer het opnieuw.

# { $file } is a path. { $mb } is a number of megabytes.
csv-too-big = { $file } is te groot voor een sonostune-meting (meer dan { $mb } MB). Kies een ander bestand.

# { $file } is a path. { $command } is a command to type. Keep it exactly as it is.
csv-not-text = { $file } is geen sonostune-meetbestand (het is geen tekstbestand). Kies een ander bestand, of meet opnieuw met: { $command }

# { $file } is a path. { $line } is a line number. { $command } is a command to type. Keep it exactly as it is.
csv-not-a-number = In { $file } staat in regel { $line } iets wat geen getal is (de frequentie, die boven 0 moet zijn, of een niveau). Kies een ander bestand, of meet opnieuw met: { $command }

# { $file } is a path. { $hz } is a frequency. { $first } and { $line } are line numbers. { $command } is a command to type. Keep it exactly as it is.
csv-twice = In { $file } staat dezelfde frequentie ({ $hz } Hz) twee keer, in regel { $first } en regel { $line }. Kies een ander bestand, of meet opnieuw met: { $command }

# { $file } is a path. { $max } is a number.
csv-too-many-bands = { $file } heeft meer dan { $max } banden, en geen enkele sonostune-meting heeft er zoveel. Kies een ander bestand.

# { $file } is a path. { $command } is a command to type. Keep it exactly as it is.
csv-no-bands = { $file } is geen sonostune-meting: er staan geen banden in. Kies een ander bestand, of meet opnieuw met: { $command }

# { $file } is a file name. { $command } is a command to type. Keep it exactly as it is.
csv-bad-setting = { $file } zegt welke instelling is gemeten, maar dat kunnen we niet lezen. Kies een ander bestand, of meet opnieuw met: { $command }

# { $host } is the address or name of a device.
net-cant-find = kan { $host } niet vinden

# { $file } is a path. { $why } is the reason from the computer.
lock-cant-open = kan { $file } niet openen: { $why }. Controleer of je in die map kunt schrijven en probeer het opnieuw.

# { $file } is a path. { $why } is the reason from the computer.
lock-cant-lock = kan { $file } niet vergrendelen: { $why }

mic-none = geen microfoon gevonden. Sluit er een aan of kies er een in de geluidsinstellingen van je systeem.

# The name shown for a microphone that has no name.
mic-name-fallback = microfoon

# { $name } is the name of the microphone. { $why } is the reason from the computer.
mic-cant-use = kan de microfoon { $name } niet gebruiken: { $why }

# { $name } is the name of the microphone. { $format } is a technical name of the sample format, for example I64.
mic-format = de microfoon { $name } stuurt { $format }-samples en die kan sonostune niet lezen. Kies een andere microfoon in de geluidsinstellingen van je systeem, of zet deze daar op 16-bits of 24-bits audio, en probeer het opnieuw.

# Said once on the error output when the computer's time zone can't be read.
clock-no-time-zone = sonostune kon de tijdzone van deze computer niet lezen, dus tijden in automatische profielen en metingen gebruiken UTC. Controleer de tijdzone in de instellingen van je systeem.

# { $why } is the reason from the computer.
file-cant-random = kon geen willekeurige getallen van het systeem krijgen om een privéadres te maken: { $why }

# { $why } is the reason from the computer.
file-cant-open-port = kon geen poort openen om het bestand aan te bieden: { $why }

file-none = er zijn geen bestanden om aan te bieden

# { $file } is a path.
file-missing = kan het bestand { $file } niet vinden

# { $host } is the address or name of a device. { $why } is the reason from the computer.
net-no-route = deze computer kan { $host } niet bereiken: { $why }

# { $tag } is the name of a field and { $action } the name of a request, both from the speaker's own language. Keep them exactly as they are.
upnp-reply-missing = geen <{ $tag }> in het antwoord op { $action }

upnp-no-layout = geen kamerindeling in het antwoord

upnp-address-changed = het adres van deze computer is veranderd

# { $method } is GET, SUBSCRIBE or similar. { $path } is an address on the device. { $code } is a number.
http-answered = { $method } { $path } antwoordde met HTTP { $code }

# Used inside other messages. { $action } is the device's own name for what it was asked, such as SetVolume. { $http } is a number.
http-action-failed = { $action } is mislukt (HTTP { $http })

# The same when the device gave its own error number too: { $code }.
http-action-failed-code = { $action } is mislukt (HTTP { $http }, UPnP { $code })

# { $why } is the reason from the computer.
discovery-cant-start = kon niet beginnen met zoeken naar speakers op dit netwerk: { $why }

discovery-cant-start-bare = kon niet beginnen met zoeken naar speakers op dit netwerk

# { $why } is the reason from the computer.
events-cant-open-port = kon geen poort openen voor de meldingen van de speaker: { $why }

calibration-incomplete = deze bewaarde afstemming heeft niet alle drie de waarden (ID, coëfficiënten en stand), dus er wordt niets verstuurd

# { $host } is the address or name of a device.
http-slow = { $host } deed er te lang over om te antwoorden. Controleer of het aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $host } is the address or name of a device.
http-too-much = { $host } stuurde veel meer dan een speaker hoort te sturen. Controleer of dat adres een Sonos-speaker is en probeer het opnieuw.

# { $host } is the address or name of a device.
http-cut-off = { $host } stopte halverwege met antwoorden. Controleer of het aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

http-bad-description = de beschrijving van het apparaat heeft een adres dat we niet kunnen gebruiken. Controleer de instellingen van het apparaat en probeer het opnieuw.

# Said when the speaker answers no to listing its favourites and playlists.
speaker-cant-list = De speaker kon zijn favorieten en afspeellijsten niet opsommen. Kijk in de Sonos-app en probeer het opnieuw.

# Said when the speaker answers no to playing a favourite or a playlist.
speaker-cant-play = De speaker wilde dat niet afspelen. Komt het van een muziekdienst, open dan de Sonos-app en controleer of je daar nog bent ingelogd. Probeer het daarna opnieuw.

server-find-slow = Het zoeken naar muziekservers duurde te lang. Controleer of deze computer op je netwerk zit en de servers aanstaan en probeer het opnieuw.

# { $name } is the name of a music server.
server-gone = { $name } heeft die map niet meer. Ga terug en zoek opnieuw.

# { $name } is the name of a music server.
server-cant-list = { $name } wilde dat niet laten zien. Controleer of de mediadeling aanstaat en probeer het opnieuw.

# The name of a music server that has no name. { $host } is its address.
server-name-fallback = Muziekserver op { $host }

speaker-button-wrong-state = De speaker kan dat nu niet doen met wat er speelt. Kijk in de Sonos-app en probeer het opnieuw.

speaker-button-no = De speaker zei nu nee tegen die knop. Kijk in de Sonos-app en probeer het opnieuw.

speaker-cant-say-playing = De speaker kon niet zeggen wat hij nu afspeelt. Kijk in de Sonos-app en probeer het opnieuw.

# { $what } is a key the program picks: read, empty, add, play or save. Keep the keys and translate only the text after them. { $why } is the reason the speaker gave.
speaker-queue-refused = { $what ->
    [read] De speaker weigerde te zeggen wat er in zijn wachtrij staat ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.
    [empty] De speaker weigerde zijn wachtrij leeg te maken ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.
    [add] De speaker weigerde nummers aan zijn wachtrij toe te voegen ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.
    [play] De speaker weigerde dat nummer af te spelen ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.
   *[save] De speaker weigerde zijn wachtrij als afspeellijst te bewaren ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.
  }

# { $what } is a key the program picks: read, switch, play or save. Keep the keys and translate only the text after them.
speaker-queue-no = { $what ->
    [read] De speaker weigerde te zeggen wat er in zijn wachtrij staat. Kijk in de Sonos-app en probeer het opnieuw.
    [switch] De speaker weigerde de wachtrij als bron te kiezen. Kijk in de Sonos-app en probeer het opnieuw.
    [play] De speaker weigerde dat nummer af te spelen. Kijk in de Sonos-app en probeer het opnieuw.
   *[save] De speaker weigerde zijn wachtrij als afspeellijst te bewaren. Kijk in de Sonos-app en probeer het opnieuw.
  }

speaker-queue-edit-no = De speaker weigerde die wijziging van zijn wachtrij. Kijk opnieuw naar de wachtrij en probeer het dan nog eens. Blijft het misgaan, kijk dan in de Sonos-app.

# { $why } is a whole sentence. { $code } is the number of the error the speaker gave.
speaker-error-code = { $why } (de speaker antwoordde met fout { $code })

# { $setting } is the name of a setting, for example "sub".
speaker-no-setting = deze speaker heeft geen instelling { $setting }

# { $setting } is the name of a setting. { $value } is the value it was asked to take.
speaker-cant-set = { $setting } kan niet op { $value } worden gezet

web-stopped = Die link antwoordt niet meer. Probeer het opnieuw, of zoek een andere streamlink.

web-old-server = Die zender gebruikt een oude soort radioserver die deze controle nog niet kan lezen. Zoek een andere streamlink voor de zender.

# What a web check says when it runs out of time.
web-slow = Die link antwoordde niet op tijd. Controleer of deze computer online is en probeer het opnieuw, of zoek een andere streamlink.

web-nothing-there = Op die link staat niets (404). Controleer of hij helemaal is gekopieerd, of zoek de huidige streamlink van de zender, en probeer het opnieuw.

# { $code } is a number, for example 403.
web-denied = De site liet ons niet binnen ({ $code }). Zoek een streamlink waarvoor je niet hoeft in te loggen en probeer het opnieuw.

# { $code } is a number, for example 500.
web-site-error = De site antwoordde met een fout ({ $code }). Probeer het over een minuut opnieuw, of zoek een andere streamlink.

web-redirect = Die link stuurt ons ergens heen waar we niet kunnen volgen. Probeer de directe streamlink van de zender.

# { $host } is the name of a web site. Said when a link on the internet points at a device on your own network or this computer.
web-private = { $host } leidt naar een apparaat op je eigen netwerk, en een link van internet mag dat misschien niet. Is dat apparaat van jou, geef dan direct zijn adres of netwerknaam, zoals http://192.168.1.20:8000/stream. Probeer anders de directe streamlink van de zender.

# { $host } is the name of a web site.
web-host-not-found = Kon { $host } niet vinden op internet. Controleer of de link goed is gekopieerd en of deze computer online is en probeer het opnieuw.

# { $host } is the name of a web site.
web-not-safe = Kon geen veilige verbinding maken met { $host }. Het beveiligingscertificaat is misschien onjuist of verlopen. Probeer de andere streamlink van de zender, of een die met http:// begint.

# { $host } is the name of a web site. { $why } is the reason from the computer.
web-cant-open = Kon { $host } niet openen: { $why }. Controleer of de link klopt en of deze computer online is en probeer het opnieuw.

web-not-sound = Die link antwoordde, maar niet met een geluidsstream. Zoek de streamlink van de zender, of een link die op .mp3, .aac of .m3u eindigt.

web-playlist-too-big = Die afspeellijst is veel groter dan een lijst met zenders. Zoek in plaats daarvan de directe streamlink van de zender.

speaker-cant-list-rooms = deze speaker kan de kamers niet opsommen

speaker-cant-identify = deze speaker kan niet zeggen wie er op een adres antwoordt

speaker-cant-change-rooms = deze speaker kan andere kamers niet veranderen

speaker-cant-browse = deze speaker kan zijn muziek niet opsommen

# { $host } is the address or name of a device. { $why } is the reason from the computer.
net-cant-reach = kan { $host } niet bereiken: { $why }

# { $host } is the address or name of a device.
net-not-a-speaker = { $host } lijkt niet op een Sonos-speaker

## Use cases: music library, playback, playlists and loading the queue

library-no-server = Geen muziekserver gevonden op dit netwerk. Heb je een NAS of een mediaserver-app, zet dan mediadeling aan in de instellingen ervan (het kan DLNA, UPnP of mediaserver heten). Zorg dat hij op hetzelfde netwerk zit als deze computer en probeer het opnieuw.

# { $why } is the reason from the computer.
library-cant-look = Kon niet zoeken naar muziekservers: { $why }. Controleer of deze computer op je netwerk zit en probeer het opnieuw.

# { $server } is the name of a music server. { $why } is the reason from the computer.
library-cant-reach = Kon { $server } niet bereiken: { $why }. Controleer of hij aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $server } is the name of a music server.
library-took-too-long = Het lezen van de nummers van { $server } duurde te lang. Kies een kleinere map, zoals één album, en probeer het opnieuw.

# { $title } is the name of a folder. { $why } is a whole sentence.
library-in-folder = In { $title }: { $why }

# { $title } is the name of a folder. { $name } is the first part of what was typed. { $shown } is a whole number.
library-in-folder-cut = In { $title }: alleen de eerste { $shown } konden worden gelezen, dus "{ $name }" staat misschien verderop. Kies een kleinere map, of zoek ernaar als dit de Sonos-bibliotheek is.

# { $title } is the name of a song. { $after } is the rest of the path the person typed.
library-is-a-song = "{ $title }" is een nummer, dus er zit niets in. Laat "{ $after }" weg.

# { $title } is the name of a folder. { $command } is a command to type. Keep it exactly as it is.
library-no-songs = In "{ $title }" staan geen nummers die de speaker kan afspelen. Kies een andere map: voer { $command } uit om rond te kijken.

# { $title } is the name of a folder. { $note } is a whole sentence saying why some songs were left out. { $command } is a command to type. Keep it exactly as it is.
library-no-songs-elsewhere = In "{ $title }" staan geen nummers die de speaker kan afspelen. { $note } Kies een andere map: voer { $command } uit om rond te kijken.

# { $title } is the name of a song. { $room } is a room name.
library-done-playing = { $title } speelt in { $room }.

# { $count } is a whole number of songs. { $title } is the name of a folder. { $room } is a room name.
library-done-replaced = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } uit "{ $title }" in de wachtrij in { $room } gezet en gestart.

# { $count } is a whole number of songs. { $title } is the name of a folder. { $room } is a room name.
library-done-added = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } uit "{ $title }" achteraan de wachtrij in { $room } toegevoegd. Wat er speelt, gaat door.

# { $count } is a whole number.
library-left-out = Weggelaten: { $count ->
    [one] { $count} ding
   *[other] { $count } dingen
  } die de speaker niet kan afspelen (video of foto's).

# { $count } is a whole number of songs.
library-first-songs = Dat zijn de eerste { $count } nummers: er zijn er meer dan er in de wachtrij van de speaker horen.

# { $title } is the name of a song. { $server } is the name of a music server.
library-wont-play = De speaker wilde "{ $title }" van { $server } niet afspelen. Controleer of { $server } aanstaat en of de speaker erbij kan en probeer het opnieuw.

# { $room } is a room name. { $why } is the reason from the computer.
queue-cant-empty = Kon de wachtrij in { $room } niet leegmaken: { $why }

# { $title } is the name of a folder. { $room } is a room name. { $why } is a whole sentence about what went wrong.
library-queue-emptied = De wachtrij in { $room } is leeggemaakt, maar "{ $title }" kwam er niet helemaal in: { $why } Speel het opnieuw af om de wachtrij te vullen.

# { $title } is the name of a folder. { $room } is a room name. { $why } is a whole sentence about what went wrong.
library-add-partial = "{ $title }" kwam niet helemaal in de wachtrij in { $room }: { $why } Een deel is misschien toegevoegd, dus kijk in de Sonos-app naar de wachtrij.

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-artists = Artiesten

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-album-artists = Albumartiesten

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-albums = Albums

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-genres = Genres

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-composers = Componisten

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-tracks = Nummers

# What the speaker's own music library calls one of its groups (the Sonos app uses the same words).
speakerlib-playlists = Afspeellijsten

# { $room } is a room name. The name the music library of a speaker gets in the list next to music servers; people can pick it by a part of it.
speakerlib-name = Sonos-bibliotheek op { $room }

# { $room } is a room name.
speakerlib-missing = { $room } heeft geen muziekbibliotheek ingesteld. Voeg er een toe: open de Sonos-app, ga naar Instellingen, dan Systeem, dan Muziekbibliotheek en voeg de map met je muziek toe.

# { $room } is a room name.
speakerlib-updating = { $room } is nog bezig met het inlezen van de muziekbibliotheek, dus de lijsten zijn nu misschien kort. Probeer het over een paar minuten opnieuw.

# { $command } is a command to type.
speakerlib-search-here = Zoeken kan vanuit een groep, zoals Albums. Bovenaan of in één album of bij één artiest kan het niet. Open eerst een groep, bijvoorbeeld: { $command }

# { $command } is a command to type.
speakerlib-search-empty = Zeg wat je zoekt, bijvoorbeeld: { $command }

speakerlib-search-long = Die zoekopdracht is te lang. Gebruik minder woorden.

# { $command } is a command to type.
speakerlib-search-again = Dit is al een lijst met zoekresultaten. Zoek in plaats daarvan vanuit de groep, bijvoorbeeld: { $command }

# { $server } is the name of a music server.
speakerlib-no-search = In { $server } kun je hier niet zoeken. Open een map en kies uit de lijst.

# { $folder } is the name of a folder. { $words } is what was searched for.
speakerlib-search-title = { $folder }: resultaten voor "{ $words }"

# { $title } is the name of a group of the music library. { $command } is a command to type.
speakerlib-too-much = "{ $title }" is de hele lijst, veel te veel om in één keer af te spelen. Open de lijst en kies er één uit, of zoek erin, bijvoorbeeld: { $command }

# { $folder } is the name of a group of the music library. { $words } is what was searched for. { $command } is a command to type.
speakerlib-too-much-search = De resultaten voor "{ $words }" in { $folder } zijn veel te veel om in één keer af te spelen. Open de lijst en kies er één uit, bijvoorbeeld: { $command }

# { $server } is the name of a music server. { $command } is a command to type.
speakerlib-not-library = Dat staat niet in { $server }. Kies er een uit de lijst, bijvoorbeeld: { $command }

# { $server } is the name of a music server. { $command } is a command to type.
speakerlib-not-a-song = Dat is geen nummer uit { $server }. Kijk nog eens in de lijst, bijvoorbeeld: { $command }

# { $title } is the name of a folder. { $room } is a room name.
library-done-replaced-whole = "{ $title }" in de wachtrij in { $room } gezet en gestart.

# { $title } is the name of a folder. { $room } is a room name.
library-done-added-whole = "{ $title }" achteraan de wachtrij in { $room } toegevoegd. Wat er speelt, gaat door.

playback-cant-reach = Kon de speaker niet bereiken. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.

# { $length } is a length of time, for example 3:45.
playback-past-end = Dat is voorbij het einde: dit nummer duurt { $length }. Probeer een eerdere tijd.

# { $room } is a room name. { $flag } is a command line option with the room, for example --room "Den". Keep it exactly as it is.
playback-following = Deze kamer speelt af wat { $room } afspeelt. Gebruik { $flag } om die kamer te bedienen.

# { $flag } is a command line option. Keep it exactly as it is.
playback-following-other = Deze kamer speelt af wat een andere kamer afspeelt. Gebruik { $flag } om die kamer te bedienen.

playback-nothing = Er speelt niets. Start eerst iets en probeer het dan opnieuw.

playback-use-tv = Gebruik de afstandsbediening van de tv of de Sonos-app.

playback-use-line-in = Gebruik het apparaat dat in de line-in speelt (een kabel die in de speaker zit), of de Sonos-app.

playback-use-app = Gebruik de Sonos-app.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
# { $instead } is a whole sentence.
playback-no-pause = { $source ->
    [tv] De tv-ingang
    [line-in] De line-in
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
    [queue] De wachtrij
   *[spotify] Spotify
  } kan hier niet op pauze worden gezet of hervat. { $instead }

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-next = { $source ->
    [tv] De tv-ingang
    [line-in] De line-in
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
    [queue] De wachtrij
   *[spotify] Spotify
  } heeft geen volgend nummer.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-previous = { $source ->
    [tv] De tv-ingang
    [line-in] De line-in
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
    [queue] De wachtrij
   *[spotify] Spotify
  } heeft geen vorig nummer.

# { $source } is a key the program picks: tv, line-in, radio, file, stream, queue or spotify. Keep the keys and translate only the text after them.
playback-no-seek = { $source ->
    [tv] De tv-ingang
    [line-in] De line-in
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
    [queue] De wachtrij
   *[spotify] Spotify
  } kan niet naar een tijdstip springen.

# { $file } is a path. { $why } is the reason from the computer.
playlist-cant-read = kon de afspeellijst { $file } niet lezen: { $why }. Controleer of het bestand er is en probeer het opnieuw.

# { $file } is a path. { $size } is a number of bytes.
playlist-too-big = De afspeellijst { $file } is te groot voor een afspeellijst ({ $size } bytes). Gebruik een kortere lijst, of geef de map.

# { $file } is a path.
playlist-not-a-playlist = { $file } is geen map of afspeellijst (.m3u of .m3u8). Geef een van die twee, of gebruik een enkel bestand met play.

# { $file } is a path. { $kinds } is a list of file types, for example mp3, flac.
playlist-no-songs-folder = Geen nummers gevonden in { $file } of de mappen daarin. Ik zocht naar bestanden van het type { $kinds }. Kies een map waar er een paar in staan.

# { $file } is a path. { $kinds } is a list of file types, for example mp3, flac.
playlist-no-songs-list = De afspeellijst { $file } heeft geen nummers die ik kan afspelen. Controleer of de paden erin kloppen: ze beginnen in de map van de afspeellijst zelf, en ik speel { $kinds }-bestanden van deze computer af.

# { $folder } is a path. { $why } is the reason from the computer.
playlist-cant-open-folder = kon de map { $folder } niet openen: { $why }. Controleer of hij er is en of je hem kunt lezen.

playlist-last-track = Dit is het laatste nummer.

# { $number } is a track number.
playlist-retrying = De speaker startte nummer { $number } niet, we proberen het opnieuw...

# { $number } and { $staying } are track numbers. { $name } is a file name.
playlist-missing = Nummer { $number } ({ $name }) is er niet meer, dus het blijft bij nummer { $staying }.

# { $number } is the number of the track playing and { $of } how many there are. { $name } is its title.
playlist-started = nummer { $number } van { $of } speelt: { $name }

# { $count } is a whole number of tracks.
playlist-over-finished = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } afgespeeld.

# { $count } is a whole number of tracks.
playlist-over-taken = Er begon iets anders te spelen op de speaker, dus de lijst stopte. { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } afgespeeld.

# { $count } is a whole number of tracks.
playlist-over-quit = Gestopt. { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } afgespeeld.

# { $count } is a whole number of tracks.
playlist-over-unchecked = Kon de speaker niet controleren, dus hij speelt misschien nog. Kijk in de Sonos-app. { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } afgespeeld.

# { $why } is the reason from the speaker.
playlist-cant-start = kon niet beginnen met afspelen: { $why }. Controleer of de speaker aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

playlist-none-played = geen enkel nummer kon worden afgespeeld. Controleer of de bestanden er nog zijn en probeer het opnieuw.

# { $name } is a file name.
playlist-none-played-named = geen enkel nummer kon worden afgespeeld ({ $name } was niet te lezen). Controleer of de bestanden er nog zijn en probeer het opnieuw.

# { $count } is the number of tracks that played. { $why } is the reason from the computer.
playlist-lost = het contact met de speaker verbroken na { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } ({ $why }). Controleer of hij aanstaat en op hetzelfde netwerk zit en speel de lijst opnieuw af.

# { $number } is a track number. { $name } is a file name. { $why } is what the speaker said.
playlist-track-failed = Kon nummer { $number } ({ $name }) niet starten. De speaker zei: { $why }. Kijk in de Sonos-app en speel de lijst opnieuw af.

# What the command line says once the queue is on its way.
load-keep-open = Laat sonostune draaien zolang de wachtrij speelt. Druk op q en Enter of op Ctrl-C om te stoppen met het delen van je nummers.

# { $room } is a room name. { $count } is a whole number of tracks.
load-replaces = Dit vervangt de wachtrij in { $room } ({ $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  }).

# { $room } is a room name. { $why } is the reason from the computer.
load-cant-see = Kon niet zien wat er in de wachtrij in { $room } staat: { $why }. Controleer of de speaker aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $room } is a room name. { $why } is the reason from the computer.
load-cant-check-group = Kon niet nagaan of { $room } samen speelt met een andere kamer: { $why }. Controleer of de speaker aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $room } is a room name. { $command } is a command to type. Keep it exactly as it is.
load-in-group = { $room } speelt samen met een andere kamer, dus zijn wachtrij hoort bij de kamer die de groep leidt. Kies die kamer, of haal deze kamer uit de groep met: { $command }

load-no-songs = Er zijn geen nummers om in de wachtrij te zetten. Kies een map of afspeellijst waar nummers in staan.

load-cant-share = Kon niet alle nummers met de speaker delen. Probeer het opnieuw.

# { $room } is a room name. { $why } is the reason from the computer.
load-emptied = De wachtrij in { $room } is leeggemaakt, maar de nummers kwamen er niet allemaal in: { $why }. Voer het commando opnieuw uit om hem te vullen.

# { $room } is a room name. { $why } is the reason from the computer.
load-partial = Niet elk nummer kwam in de wachtrij in { $room }: { $why }. Sommige zijn misschien toegevoegd, dus kijk in de Sonos-app naar de wachtrij.

# { $room } is a room name. { $why } is the reason from the computer.
load-wont-start = De nummers staan in de wachtrij in { $room }, maar die wilde niet starten: { $why }. Controleer of de speaker aanstaat en voer het commando opnieuw uit.

# { $count } is a whole number of tracks. { $room } is a room name.
load-started-replace = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } in de wachtrij in { $room } gezet en gestart.

# { $count } is a whole number of tracks. { $room } is a room name.
load-started-add = { $count ->
    [one] { $count } nummer
   *[other] { $count } nummers
  } achteraan de wachtrij in { $room } toegevoegd. Wat er speelt, gaat door.

# { $why } is the reason from the computer.
load-lost = het contact met de speaker verbroken ({ $why }). Controleer of hij aanstaat en op hetzelfde netwerk zit en voer het commando opnieuw uit. De nummers spelen pas als je dat doet.

# { $room } is a room name.
load-stopped = Gestopt met het delen van je nummers. Wat in { $room } speelt, is met rust gelaten. De nummers staan nog in de wachtrij, maar spelen pas als je het commando opnieuw uitvoert.

# Joined after other messages with a space.
load-gone = Ze staan nog in de wachtrij, maar spelen pas als je het commando opnieuw uitvoert.

# { $room } is a room name. { $gone } is the sentence from load-gone.
load-over-taken = Er begon iets anders te spelen in { $room }, dus we zijn gestopt met het delen van je nummers. { $gone }

load-over-unchecked = Gestopt met het delen van je nummers. Kon de speaker niet controleren, dus hij speelt misschien nog. Kijk in de Sonos-app.

# { $gone } is the sentence from load-gone.
load-over-replace = De muziek gestopt en gestopt met het delen van je nummers. { $gone }

# { $gone } is the sentence from load-gone.
load-over-add = Gestopt met het delen van je nummers. { $gone } Wat speelde, is met rust gelaten.

## Tuning and audio formats

# { $url } is a web address. Keep it exactly as it is.
tuning-report = Meld dit alsjeblieft op { $url }

# { $count } is a whole number of bytes.
tuning-size-bytes = { $count ->
    [one] { $count } byte
   *[other] { $count } bytes
  }

# { $count } is a whole number of kilobytes.
tuning-size-kb = { $count } KB

# { $count } is a whole number of megabytes.
tuning-size-mb = { $count } MB

tuning-allow-mac = Sta inkomende verbindingen voor sonostune toe in Systeeminstellingen, Netwerk, Firewall en probeer het opnieuw.

tuning-allow-other = Een firewall blokkeert misschien de meldingen van de speaker. Sta inkomende verbindingen voor sonostune toe en probeer het opnieuw.

# { $why } is the reason from the computer. { $allow } is a whole sentence.
tuning-cant-ask = kon de speaker niet om zijn meldingen vragen: { $why }. { $allow }

# { $size } and { $max } are sizes, for example 3 KB. { $report } is a whole sentence.
tuning-notice-too-big = De speaker stuurde een melding van { $size }, meer dan de { $max } die we accepteren. Er is niets bewaard. { $report }

# { $report } is a whole sentence.
tuning-notice-not-text = De speaker stuurde een melding die geen tekst is die we kunnen lezen. Er is niets bewaard. { $report }

# { $seconds } is a whole number. { $allow } is a whole sentence.
tuning-no-notice = De speaker stuurde binnen { $seconds ->
    [one] { $seconds } seconde
   *[other] { $seconds } seconden
  } geen melding, dus er valt niets te bewaren. { $allow }

tuning-warn-no-tuning = In de melding van de speaker zat geen kamerafstemming. De kamer is misschien niet afgestemd, of deze speaker meldt het niet. De namen van wat er wel in zat, zijn bewaard, zodat we kunnen zien wat er ontbrak.

# { $part } is a key the program picks: ID, coefficients or mode. Keep the keys and translate only the text after them. Each says the part with its article, for example "the ID".
tuning-part = { $part ->
    [ID] het ID
    [coefficients] de coëfficiënten
   *[mode] de stand
  }

tuning-warn-none-reported = De speaker meldde geen van het ID, de coëfficiënten of de stand.

# { $has } and { $lacks } are lists of parts, each with its article, for example "the ID and the mode".
tuning-warn-incomplete = De speaker meldde { $has }, maar niet { $lacks }. Een kopie zonder alle drie is onvolledig.

# { $names } is a list of names from the speaker.
tuning-warn-unreadable = Deze delen van de melding hadden geen waarde die we konden lezen: { $names }. Ze zijn weggelaten uit de lijst. Alleen de kalibratiewaarden en de namen van de andere delen worden bewaard.

# { $why } is the reason from the computer.
tuning-warn-no-status = Kon de speaker niet om zijn afstemmingsstatus vragen ({ $why }). De rest is bewaard.

# { $why } is the reason from the computer.
tuning-warn-no-about = Kon het model en de softwareversie van de speaker niet lezen ({ $why }). De rest is bewaard.

# Two items joined, for example "a or b".
list-or-two = { $first } of { $second }

# Three or more items joined: { $rest } is the items before the last, already joined.
list-or-last = { $rest } of { $last }

# Said in the line shown after a save.
tuning-none-reported = niets gemeld

tuning-yes = ja

# { $count } is a whole number.
tuning-characters = { $count ->
    [one] { $count } teken
   *[other] { $count } tekens
  }

# { $id }, { $coefficients } and { $mode } are values or the words for none reported.
tuning-summary = Kalibratie-ID: { $id }. Coëfficiënten: { $coefficients }. Stand: { $mode }.

# { $line } is a line from the file.
tuning-line-no-equals = een regel zonder "=" erin: { $line }.

# { $value } is what the file had.
tuning-time-bad = de bewaarde tijd is geen getal: { $value }.

# { $name } is the name of a value.
tuning-raw-orphan = een ruwe waarde voor { $name } zonder waarde ervoor.

# { $found } and { $wanted } are format numbers.
tuning-format-other = dit bestand heeft formaat { $found } en deze sonostune leest formaat { $wanted }. Werk sonostune bij en probeer het opnieuw.

# { $command } is a command to type. Keep it exactly as it is.
tuning-format-none = dit lijkt niet op een bestand van { $command } (geen formaatregel).

# The saved file for a person to read. The lines below it are indented by the program.
tuning-describe-title = Bewaarde kamerafstemming

# { $value } is a date and time. Keep the spaces so the lines line up.
tuning-label-saved = bewaard     { $value }

# { $value } is a room name.
tuning-label-room = kamer       { $value }

# { $value } is the speaker model.
tuning-label-model = model       { $value }

# { $value } is the speaker software version.
tuning-label-software = software    { $value }

tuning-from-notice = Uit de melding van de speaker

tuning-from-asking = Uit het vragen aan de speaker

# { $title } is the name of a group of values.
tuning-group-nothing = { $title }: niets

# { $title } is the name of a group of values.
tuning-group-head = { $title }:

tuning-describe-footer = Het bestand bevat elke waarde in zijn geheel.

# { $head } is the start of a long value. { $count } is its length in characters.
tuning-cut = { $head }... ({ $count ->
    [one] { $count } teken
   *[other] { $count } tekens
  })

# { $role } is a key the program picks: main, sub, left-rear, right-rear, left or right. Keep the keys and translate only the text after them. Each is a label for one speaker, shown before a colon.
tuning-role = { $role ->
    [main] Hoofdspeaker
    [sub] Sub
    [left-rear] Linker achterspeaker
    [right-rear] Rechter achterspeaker
    [left] Linker speaker
   *[right] Rechter speaker
  }

# { $number } is a whole number. A label for a speaker bonded to the room whose place we could not tell, shown before a colon.
tuning-role-other = Andere speaker { $number }

# { $speaker } is a label for one speaker.
tuning-watch-listening = { $speaker }: luistert mee.

# { $speaker } is a label for one speaker.
tuning-watch-listening-again = { $speaker }: luistert weer mee.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-cant = { $speaker }: luisteren lukt niet ({ $why }). De andere speakers gaan door.

# { $speaker } is a label for one speaker. { $why } is the reason.
tuning-watch-lost = { $speaker }: de verbinding is weg ({ $why }). We proberen het opnieuw.

# The reason given when a speaker stops sending notices without saying so.
tuning-watch-why-dropped = hij stuurt geen meldingen meer

# The reason given when the computer was asleep and the speakers were asked again.
tuning-watch-why-slept = de computer sliep

# Why a speaker is not listened to: it turned the request away. Said inside a longer message.
tuning-watch-why-refuses = hij laat ons niet meeluisteren

tuning-watch-ready = Start nu Trueplay in de Sonos-app. Druk hier op Ctrl-C als het klaar is.

# { $time } is a length of time, for example 0:30:00.
tuning-watch-ready-for = Start nu Trueplay in de Sonos-app. Dit stopt vanzelf na { $time }, of druk op Ctrl-C als het klaar is.

# { $speaker } is a label for one speaker.
tuning-watch-silent = { $speaker }: nog geen melding. We blijven luisteren.

# { $speaker } is a label for one speaker. { $name } is the name of a tuning value, keep it as it is. { $length } is how long the value is, for example 120 characters.
tuning-watch-value-new = { $speaker }: { $name } kwam binnen ({ $length }).

tuning-watch-value = { $speaker }: { $name } is veranderd ({ $length }).

# { $speaker } is a label for one speaker. { $name } is the name of a tuning value, keep it as it is. { $length } is how long the value is.
tuning-watch-value-again = { $speaker }: { $name } is terug op een eerdere waarde ({ $length }).

# { $speaker } is a label for one speaker. { $names } is a list of names of tuning values, keep them as they are.
tuning-watch-status = { $speaker }: het antwoord over de stand van de afstemming heeft nieuwe of veranderde waarden: { $names }.

# { $speaker } is a label for one speaker. { $names } is a list of names the speaker used for the first time, keep them as they are.
tuning-watch-names = { $speaker }: in zijn meldingen zitten nu onderdelen die hij eerder niet stuurde: { $names }.

# { $speaker } is a label for one speaker. { $names } is a list of names of tuning values, keep them as they are.
tuning-watch-unreadable = { $speaker }: deze onderdelen van de afstemming hadden geen waarde die we konden lezen: { $names }.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-status-failed = { $speaker }: de afstemmingsstatus opvragen lukte niet ({ $why }). We blijven luisteren.

# { $speaker } is a label for one speaker. { $size } and { $max } are sizes, for example 3 KB. { $report } is a whole sentence.
tuning-watch-too-big = { $speaker }: een melding van { $size } was te groot (we nemen er maximaal { $max } aan). Er is niets van bewaard. { $report }

# { $speaker } is a label for one speaker. { $report } is a whole sentence.
tuning-watch-not-text = { $speaker }: een melding zonder leesbare tekst is geweigerd. Er is niets van bewaard. { $report }

# { $speaker } is a label for one speaker. { $count } is a whole number.
tuning-watch-missed = { $count ->
    [one] { $speaker }: er ging een melding verloren. We vragen de speaker om alles opnieuw te sturen.
   *[other] { $speaker }: er gingen { $count } meldingen verloren. We vragen de speaker om alles opnieuw te sturen.
  }

# { $speaker } is a label for one speaker.
tuning-watch-wont-listen = { $speaker }: laat ons niet meeluisteren, dus vragen we in plaats daarvan naar zijn status. Af en toe proberen we het opnieuw.

# { $speaker } is a label for one speaker. { $name } is the name of a part. { $length } is a length in characters.
tuning-watch-other = { $speaker }: { $name } kwam binnen, een onderdeel waarvan we de waarde niet bewaren ({ $length }). Alleen de naam en de lengte van de waarde worden bewaard.

# { $speaker } is a label for one speaker. { $names } is a list of names.
tuning-watch-new-actions = { $speaker }: er zijn nieuwe afstemmingsacties in zijn service verschenen terwijl we luisterden: { $names }.

# { $speaker } is a label for one speaker. { $why } is the reason from the computer.
tuning-watch-problem = { $speaker }: { $why }.

# { $problems } is a few short sentences, one for each speaker. { $allow } is a whole sentence.
tuning-watch-nobody = We konden naar geen enkele speaker luisteren. { $problems } { $allow }

# { $seconds } is a whole number. { $allow } is a whole sentence.
tuning-watch-no-notice = Geen enkele speaker stuurde binnen { $seconds ->
    [one] { $seconds } seconde
   *[other] { $seconds } seconden
  } een melding, dus een Trueplay-meting zouden we niet zien. { $allow }

# { $file } is a path. { $why } is the reason from the computer.
tuning-watch-cant-keep = Schrijven naar { $file } lukte niet: { $why }.

# { $why } is a whole sentence.
tuning-watch-cant-write = { $why } We blijven luisteren, bewaren wat binnenkomt en proberen het opnieuw te schrijven bij elke nieuwe waarde. Controleer of je daar mag schrijven en of de schijf niet vol is.

# { $file } is a path.
tuning-watch-write-back = Schrijven naar { $file } lukt weer. Alles wat moest wachten staat erin.

# Shown in place of the address of a speaker, which this command never shows.
tuning-watch-address-hidden = (adres verborgen)

# { $time } is a length of time, for example 0:12:05.
tuning-watch-stopped = Gestopt na { $time }.

# { $time } is a length of time, for example 0:30:00.
tuning-watch-time-up = De tijd die je koos is om. Gestopt na { $time }.

# { $speaker } is a label for one speaker. { $notices } and { $changes } are whole numbers.
tuning-watch-unit-got = { $speaker }: { $notices ->
    [one] 1 melding
   *[other] { $notices } meldingen
  }, { $changes ->
    [one] 1 waarde van de afstemming kwam binnen
   *[other] { $changes } waarden van de afstemming kwamen binnen
  }.

# { $speaker } is a label for one speaker.
tuning-watch-unit-silent = { $speaker }: er kwam geen melding van.

# { $speaker } is a label for one speaker. { $changes } is a whole number.
tuning-watch-unit-asked = { $changes ->
    [one] { $speaker }: laat ons niet meeluisteren, dus we hebben in plaats daarvan naar zijn status gevraagd. Er kwam 1 afstemmingswaarde binnen.
   *[other] { $speaker }: laat ons niet meeluisteren, dus we hebben in plaats daarvan naar zijn status gevraagd. Er kwamen { $changes } afstemmingswaarden binnen.
  }

# { $speaker } is a label for one speaker. { $names } is a list of names. { $link } is a web address.
tuning-watch-unit-others = { $speaker }: er kwamen onderdelen binnen die we niet kennen: { $names }. Alleen hun namen en de lengte van hun waarden worden bewaard, niet de waarden. Laat het ons weten: { $link }

tuning-watch-got-tuning = Er kwamen waarden van de afstemming binnen. Ze zijn bewaard precies zoals de speakers ze stuurden.

tuning-watch-got-nothing = Er kwamen geen waarden van de afstemming binnen. Of Trueplay was niet klaar terwijl we luisterden, of deze speakers geven een afstemming niet zo door. De namen van wat ze wel stuurden staan in het bestand, zodat we kunnen zien wat er ontbrak.

# { $file } is a path.
tuning-watch-file = Bewaard in { $file }

format-no-input-connected = Geen ingang aangesloten

format-stereo = Stereo

format-no-input = Geen ingang

format-no-audio = Geen audio

format-multichannel-pcm = Meerkanaals PCM 5.1

# { $code } is the speaker's own number for a format.
format-unknown = Onbekend ({ $code })

## Measurement log lines and files

measure-mic-blocked = We hoorden alleen stilte van de microfoon, dus die wordt waarschijnlijk geblokkeerd. Op een Mac: Systeeminstellingen > Privacy en beveiliging > Microfoon en zet sonostune aan (of de terminal-app waarmee je het startte). Op Windows: Instellingen > Privacy en beveiliging > Microfoon en sta bureaubladapps toe. Probeer het daarna opnieuw.

# The quiet room was recorded for less time than asked: the microphone stopped or was unplugged.
measure-short-quiet = De microfoon stopte met luisteren voordat het stille deel klaar was, dus de uitkomst zou niets betekenen. Controleer of de microfoon nog is aangesloten en probeer het opnieuw.
# { $secs } is the length of a pass in seconds, { $rate } the microphone's sample rate in Hz, { $least } the shortest pass that works in seconds. { $flag } is an option: keep it as it is.
measure-pass-too-short = Elke meting duurt { $secs } seconden, en dat is te kort voor deze microfoon (hij luistert op { $rate } Hz), dus er zou niets te meten zijn. Gebruik metingen van minstens { $least } seconden met { $flag } en probeer het opnieuw.

# A pass the microphone barely heard: the noise stopped, or the mic did.
measure-too-quiet = De microfoon hoorde de testruis in een van de rondes nauwelijks, dus de uitkomst zou niets betekenen. Controleer of de speaker speelt en de microfoon niet is afgedekt. Misschien is het ook te rumoerig in de kamer: zet ventilatoren en andere geluiden uit, zet de microfoon dichter bij de speaker en probeer het opnieuw.

# The speaker still plays after it was asked to stop, so the quiet room would have sound in it. { $kind } is a key the program picks (tv, queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what plays, for session and other.
measure-wont-stop = { $kind ->
    [tv] De tv stuurt nog geluid nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet het tv-geluid uit of zet de tv uit en probeer het opnieuw.
    [queue] De wachtrij speelde nog nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet hem op pauze in de Sonos-app en probeer het opnieuw.
    [line-in] De line-in speelde nog nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet uit wat op de line-in is aangesloten en probeer het opnieuw.
    [radio] De radio speelde nog nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet hem op pauze in de Sonos-app en probeer het opnieuw.
    [session] { $source } speelde nog nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet het op pauze in die app en probeer het opnieuw.
    [other] Wat eerder speelde ({ $source }) bleef spelen nadat de speaker de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet het op pauze in de Sonos-app en probeer het opnieuw.
   *[unknown] De speaker speelde nog nadat hij de opdracht kreeg om te stoppen, dus het stille deel zou geluid bevatten en de uitkomst zou niets betekenen. Zet het op pauze in de Sonos-app en probeer het opnieuw.
  }

# { $name } is the name of the microphone. { $rate } is a number of hertz. { $db } is a level in dBFS.
measure-mic-works = de microfoon werkt: { $name } op { $rate } Hz, kamerruis { $db } dBFS

# { $room } is a room name. { $why } is the reason from the computer.
measure-log-cant-ask-group = kon niet vragen met welke kamers { $room } is gegroepeerd: { $why }

# { $room } is a room name.
measure-log-leaving-group = { $room } voor de meting uit zijn groep halen

# { $why } is the reason from the computer.
measure-log-note-stays = Kon de notitie over deze meting niet verwijderen ({ $why }). Hij wordt bij de volgende start opnieuw bekeken en vindt dan niets om terug te zetten.

# { $why } is the reason from the computer.
measure-log-open-mark = Kon de notitie over deze meting niet bijwerken ({ $why }). Als het terugzetten halverwege stopt, kan de volgende start de veranderde instelling voor jouw eigen keuze aanzien. Controleer hem daarna dus in de Sonos-app.

# { $name } is the name of the microphone. { $rate } is a number of hertz.
measure-log-mic = microfoon: { $name } @ { $rate } Hz

# Said before the speaker is asked to stop what plays for the quiet room, so it only says what sonostune does afterwards. { $kind } is a key the program picks (tv, queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what plays, for session and other.
measure-log-stopping = { $kind ->
    [tv] het tv-geluid stoppen voor het stille deel (de tv-ingang wordt daarna weer gestart)
    [queue] de wachtrij stoppen voor het stille deel. sonostune start die daarna niet opnieuw
    [line-in] de line-in stoppen voor het stille deel. sonostune start die daarna niet opnieuw
    [radio] de radio stoppen voor het stille deel. sonostune start die daarna niet opnieuw
    [session] { $source } stoppen voor het stille deel. sonostune kan het daarna niet opnieuw starten
    [other] { $source } stoppen voor het stille deel. sonostune start het daarna niet opnieuw
   *[unknown] wat speelt stoppen voor het stille deel. sonostune start het daarna niet opnieuw
  }

# Said after everything is put back, only when the speaker was seen to stop. { $kind } is a key the program picks (queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what played, for session and other.
measure-log-start-again = { $kind ->
    [queue] De wachtrij is gestopt. Start hem zelf opnieuw, in de Sonos-app.
    [line-in] De line-in is gestopt. Start hem zelf opnieuw, in de Sonos-app.
    [radio] De radio is gestopt. Start hem zelf opnieuw, in de Sonos-app.
    [session] { $source } is gestopt. Start het zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
    [other] Wat eerder speelde ({ $source }) is gestopt. Start het zelf opnieuw, in de Sonos-app.
   *[unknown] Wat eerder speelde is gestopt. Start het zelf opnieuw, in de Sonos-app.
  }

# Said after everything is put back when the speaker was asked to stop but was not seen to, for example because it could not be read. { $kind } is a key the program picks (session or other): keep the keys. { $source } is the name of the app, for session.
measure-log-stop-unconfirmed = { $kind ->
    [session] sonostune probeerde { $source } te stoppen, maar kon niet controleren of dat gelukt is. Is het gestopt, start het dan zelf opnieuw in de app. Speelt het dan nog niet, kies in die app opnieuw de speaker.
   *[other] sonostune probeerde de muziek te stoppen, maar kon niet controleren of dat gelukt is. Is het gestopt, start het dan zelf opnieuw, in de Sonos-app.
  }

# Said after everything is put back, only when the speaker was seen to stop, and the source is not back (the error that follows says what to do). { $kind } is a key the program picks (queue, line-in, radio, session, other or unknown): keep the keys. { $source } is the name of the app or of what played, for session and other.
measure-log-stopped = { $kind ->
    [queue] De wachtrij is gestopt.
    [line-in] De line-in is gestopt.
    [radio] De radio is gestopt.
    [session] { $source } is gestopt.
    [other] Wat eerder speelde ({ $source }) is gestopt.
   *[unknown] Wat eerder speelde is gestopt.
  }

# Said after everything is put back when the speaker was asked to stop but was not seen to, and the source is not back (the error that follows says what to do). { $kind } is a key the program picks (session or other): keep the keys. { $source } is the name of the app, for session.
measure-log-stop-unchecked = { $kind ->
    [session] sonostune probeerde { $source } te stoppen, maar kon niet controleren of dat gelukt is.
   *[other] sonostune probeerde de muziek te stoppen, maar kon niet controleren of dat gelukt is.
  }

# { $secs } is a number of seconds.
measure-log-silence = { $secs } s luisteren naar de kamer (stilte)

# { $db } is a level in dBFS.
measure-log-noise = kamerruis { $db } dBFS

# { $n } is the number of this pass and { $total } how many there are. { $name } is the name of the setting and { $state } the value it has in this pass.
measure-log-pass = ronde { $n }/{ $total } { $name } { $state }, luisteren

# { $name } is the name of the setting and { $state } the value it had in this pass. { $db } is a level in dBFS.
measure-log-heard = ronde { $n }/{ $total } { $name } { $state }  gehoord { $db } dBFS

# { $what } is the name of a setting, or the volume. { $value } is the value.
measure-item-ok = { $what } { $value }

# { $what } is the name of a setting, or the volume. { $got } and { $want } are values.
measure-item-not-restored = { $what } NIET teruggezet (is { $got }, was { $want })

# { $what } is the name of a setting, or the volume.
measure-item-unverified = { $what } niet gecontroleerd (kon de speaker niet lezen)

# { $why } is the reason from the computer.
measure-source-not-restored = NIET teruggezet ({ $why })

# { $label } is the name of a source.
measure-source-still = NIET teruggezet (de bron is nog { $label })

# { $label } is the name of a source.
measure-source-unverified = { $label } (niet gecontroleerd: kon het niet teruglezen)

# The line in the log after everything is put back. { $setting } and { $volume } are short phrases made by the measure-item messages. { $source } says what was playing.
measure-put-back = teruggezet: { $setting }, { $volume }, bron { $source }

# As measure-put-back, with { $group } saying what happened to the group.
measure-put-back-group = teruggezet: { $setting }, { $volume }, bron { $source }, { $group }

measure-group-not-restored = groep NIET teruggezet

## JSON errors

# Said in --json output.
json-cant-write = Kon het antwoord niet als JSON schrijven.

# Said in --json output. Keep --json as it is.
json-run-again = Voer het commando opnieuw uit zonder --json.

# Said in --json output when the command line can't be read.
json-cant-read-command = Kon dat commando niet lezen.

# Said in --json output. Keep the commands and --help as they are.
json-see-help = Voer sonostune --help uit om de commando's te zien, of sonostune COMMAND --help voor een ervan.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused = --json werkt niet met { $command }.

# { $command } is the name of a command. Keep it exactly as it is. The commands listed at the end are command names: keep them as they are.
json-refused-advice = { $command } blijft draaien of stelt vragen, dus voer het uit zonder --json. Deze commando's werken wel met --json: rooms, status, now, volume en de andere instellingen, profiles, favourites, playlists, queue, library, alarm, auto list, sleep, compare, en play met een favoriet, een Sonos-afspeellijst of een weblink.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-once-advice = { $command } toont zijn antwoord als tekst en heeft geen JSON-vorm, dus voer het uit zonder --json.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-without-yes = { $command } stelt een vraag, en --json vraagt nooit iets.

# { $command } is the name of a command. Keep it exactly as it is.
json-refused-without-yes-advice = Zet --yes erbij om zonder de vraag door te gaan. Voer { $command } eerst zonder --json uit als je de waarschuwing wilt lezen.

# Said in --json output when the speaker does not report a setting.
json-speaker-no-say = De speaker zegt het niet.

## Spectrum

spectrum-no-audio = er zit geen audio in dat bestand. Probeer een MP3-, FLAC-, WAV- of M4A-bestand.

spectrum-cant-read = kon geen audio uit dat bestand lezen. Probeer een MP3-, FLAC-, WAV- of M4A-bestand.

spectrum-too-short = dat bestand is te kort om een spectrum te tonen

# { $file } is a path. { $rate } is a number of hertz, { $secs } a number of seconds and { $bands } a number of bands.
spectrum-header = spectrum van { $file }: { $rate } Hz, de eerste { $secs } s, { $bands } banden

## The command line

# Said when nothing answers on the network. The lines that start with { "  * " } are a list: keep each as its own line. { "  * " } is a bullet with two spaces before it.
connect-none-found = { connect-none-found-short }
    { connect-none-found-details }

# The short sentence the window shows when nothing answers on the network. The checklist is behind a "details" header.
connect-none-found-short = We konden geen Sonos-speaker vinden op dit netwerk.

# The checklist that follows connect-none-found-short. The lines that start with { "  * " } are a list: keep each as its own line. { "  * " } is a bullet with two spaces before it.
connect-none-found-details =
    { "  * " }Zit de speaker in het stopcontact en staat hij aan?
    { "  * " }Zit deze computer op hetzelfde wifi- of kabelnetwerk als de speaker? Een gastnetwerk of een VPN houdt ze uit elkaar.
    { "  * " }Mag sonostune rondkijken op je netwerk? Op een Mac is dat een privacyinstelling: Systeeminstellingen > Privacy en beveiliging > Lokaal netwerk (of sta de terminal-app toe waarmee je het startte).
    { "  * " }Zit er een firewall in de weg? Kies op Windows Toestaan als Windows erom vraagt, of sta sonostune toe onder Windows-beveiliging > Firewall en netwerkbeveiliging > Een app toestaan via de firewall. Sta op Linux verkeer van je thuisnetwerk toe in je firewall (met ufw: sudo ufw allow from 192.168.1.0/24, met je eigen netwerk).
    { "  * " }Of geef het adres van de speaker, bijvoorbeeld 192.168.1.20. De Sonos-app toont het onder Instellingen > Systeem > Over mijn systeem.
    Probeer het daarna opnieuw.

## On a phone

# Said when a search found nothing and Wi-Fi is switched off on the phone.
find-phone-wifi-off = Wifi staat uit op deze telefoon, dus hij kan je speakers niet zien. Zet wifi aan, maak verbinding met hetzelfde netwerk als je speakers en probeer het opnieuw.

# Said when a search found nothing and the phone is not joined to a Wi-Fi network.
find-phone-no-wifi = Deze telefoon zit niet op wifi, dus hij kan je speakers niet zien. Mobiele data kan er niet bij. Maak verbinding met hetzelfde wifi-netwerk als je speakers en probeer het opnieuw.

# Said when a search found nothing on a phone where Android 17 or newer keeps sonostune off the home network until the person allows it.
find-phone-no-local-network = Android laat sonostune niet bij apparaten op je thuisnetwerk, dus het kan je speakers niet zien. Open de instellingen van de telefoon, sta Apparaten in de buurt (lokaal netwerk) toe voor sonostune en probeer het opnieuw.

# Said when a search found nothing and a VPN is on.
find-phone-vpn = Er staat een VPN aan en die kan je speakers voor deze telefoon verbergen. Zet de VPN uit, of sta toe dat hij bij apparaten op je thuisnetwerk kan, en probeer het opnieuw.

# Said when a search found nothing and the phone is on Wi-Fi with no VPN. The guest network and the router are guesses, so they say "might".
find-phone-none = We konden geen Sonos-speaker vinden op dit wifi-netwerk. Controleer of de speaker in het stopcontact zit en aanstaat. Deze telefoon zit misschien op een gastnetwerk, of je router houdt apparaten misschien uit elkaar (sommige routers noemen dit "client isolation" of "AP isolation"). Maak verbinding met je hoofdnetwerk, of typ het adres van de speaker (de Sonos-app toont het onder Instellingen, Systeem, Over mijn systeem), en probeer het opnieuw.

# Said when a search found nothing and the phone can't say what it is connected to. It does not claim the phone is on Wi-Fi.
find-phone-unknown = We konden geen Sonos-speaker vinden. Controleer of de speaker in het stopcontact zit en aanstaat, en of deze telefoon op hetzelfde wifi-netwerk zit als de speaker, zonder VPN. Een gastnetwerk kan ze uit elkaar houden, en een router die apparaten uit elkaar houdt ook (sommige routers noemen dit "client isolation" of "AP isolation"). Je kunt ook het adres van de speaker typen (de Sonos-app toont het onder Instellingen, Systeem, Over mijn systeem) en het dan opnieuw proberen.

# { $command } is a command to type. Keep it exactly as it is.
cli-address-tip = Om een adres te gebruiken: { $command }

# { $command1 } and { $command2 } are commands to type. Keep them exactly as they are.
cli-no-window = Deze kopie van sonostune is zonder venster gebouwd. Probeer `{ $command1 }`, of `{ $command2 }` voor alle commando's.

# { $name } is a room name.
cli-recover-nothing = Er wacht niets om teruggezet te worden voor { $name }.

cli-recover-busy = Een andere sonostune gebruikt deze kamer nu. Wacht tot die klaar is of stop hem en probeer het opnieuw.

# Said when there is more than one room. The lines after it are commands.
cli-pick-head = Er is meer dan één kamer. Kies degene die je wilt bedienen (sonostune onthoudt hem):

# { $command } is a command to type. Keep it exactly as it is.
cli-pick-tail = Of voeg --room toe aan één commando, bijvoorbeeld: { $command }

# Shown after a room in the list of rooms.
cli-room-pinned = vastgezet

# Shown after a room in the list of rooms.
cli-room-in-use = in gebruik

# { $command } is a command to type. Keep it exactly as it is.
cli-rooms-pick = kies er een met: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-rooms-pin = zet de kamers die je het meest gebruikt bovenaan met: { $command }

# { $room } is a room name. { $address } is its address.
cli-now-controls = sonostune bedient nu { $room } ({ $address })

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-settings = instellingen   { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-profiles = profielen     { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-measurements = metingen      { $path }

# { $path } is a folder. Keep the spaces so the lines line up.
cli-paths-tuning = kamerafstemming { $path }

cli-paths-footer = Alles wat sonostune bewaart, staat in die ene map. Verwijder hem om opnieuw te beginnen.

# { $variable } is the name of an environment variable. Keep it exactly as it is.
cli-paths-none = Er is geen instellingenmap, omdat sonostune je thuismap niet kan vinden. Zet de omgevingsvariabele { $variable } op een map waarin je kunt schrijven en alles wordt daar bewaard.

# { $room } is a room name.
cli-watch-start = het tv-audioformaat op { $room } wordt in de gaten gehouden. Ctrl-C stopt het.

# { $time } is how long it has been, for example 0:00:05. { $format } is the name of an audio format.
cli-watch-line = na { $time }  { $format }

# { $room } is a room name.
cli-events-start = { $room } wordt in de gaten gehouden op veranderingen. Ctrl-C stopt het.

# { $time } is how long it has been, for example 0:00:05. { $what } says what changed.
cli-events-line = na { $time }  { $what }

cli-events-stopping = stoppen, een moment

cli-events-quitting = meteen stoppen

# { $value } is a number from 0 to 100.
cli-events-volume = volume { $value }

cli-events-muted = gedempt

cli-events-unmuted = geluid weer aan

# { $state } is a key the program picks: playing, paused, stopped or starting. Keep the keys and translate only the text after them.
cli-events-state = { $state ->
    [playing] speelt nu
    [paused] gepauzeerd
    [stopped] gestopt
   *[starting] start
  }

# { $track } is the title and the artist of the track, for example "Song - Band".
cli-events-track = nummer: { $track }

cli-events-track-none = geen nummer

# { $source } is the name of a source of sound, for example TV or radio.
cli-events-source = bron: { $source }

# { $rooms } is a list of room names.
cli-events-group = speelt samen met { $rooms }

cli-events-group-none = speelt alleen

# { $format } is the name of an audio format.
cli-events-format = tv-audioformaat: { $format }

# { $what } says how one thing is when it starts, for example "volume 20".
cli-events-initial = nu: { $what }

events-unreachable = De speaker antwoordt niet meer. sonostune blijft het proberen en zegt het als hij terug is. Controleer of de speaker aanstaat en op hetzelfde netwerk zit.
events-reachable = De speaker antwoordt weer.

# Said next to a profile you saved yourself.
cli-profile-saved = door jou bewaard
# { $name } is one of the four built-in profiles. Said next to it in the list when you saved your own sound in it.
cli-profile-changed = jouw eigen geluid. sonostune remove { $name } zet het origineel terug

# { $apply } and { $save } are commands to type. Keep them exactly as they are.
cli-profiles-hint = pas er een toe met: { $apply }    bewaar je eigen: { $save }

# { $leader } is a room name.
cli-plays-with = speelt samen met { $leader }

cli-cant-see-rooms = Kon de andere kamers niet vinden. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.

# { $room } is a room name.
cli-tuning-asking = { $room } wordt om zijn kamerafstemming gevraagd. Er wordt niets op de speaker veranderd.

# { $file } is a path.
cli-tuning-saved = Bewaard in { $file }

# { $room } is a room name.
cli-tuning-watch-start = We luisteren naar { $room } en de speakers die eraan gekoppeld zijn. Er verandert niets aan de speakers en ze maken geen geluid.

# { $room } is a room name. { $why } is the reason from the computer.
cli-tuning-watch-no-bonded = We konden niet lezen welke speakers aan { $room } gekoppeld zijn ({ $why }). We luisteren alleen naar de hoofdspeaker.

# { $copy } is a path.
cli-tuning-watch-unsaved-copy = Een deel van wat binnenkwam kon niet in het bestand worden bewaard. We hebben het in plaats daarvan bewaard in { $copy }. Bewaar dat bestand.

cli-tuning-watch-unsaved-shown = Een deel van wat binnenkwam kon niet in een bestand worden bewaard. Het staat hieronder, zodat er niets verloren gaat. Kopieer het naar een veilige plek.

# { $title } is the name of what plays. { $room } is a room name.
cli-playing-on = { $title } speelt op { $room }

# { $room } is a room name.
cli-speaking-on = spreekt op { $room }

# --favourite and --playlist are options: keep them as they are.
cli-say-what-to-play = Zeg wat er moet spelen: een bestand, een map, een weblink, of --favourite of --playlist met een naam.

# { $flags } is a list of command line options, for example --queue, --add. Keep them as they are. { $count } is how many.
cli-link-only = { $count ->
    [one] { $flags } werkt alleen met bestanden en mappen van deze computer. Laat het weg, of speel een bestand af.
   *[other] { $flags } werken alleen met bestanden en mappen van deze computer. Laat ze weg, of speel een bestand af.
  }

# { $command } is a command to type. Keep it exactly as it is.
cli-web-hint = De speaker speelt het af vanaf internet, dus je kunt dit venster sluiten. Om te stoppen: { $command }.

# --add, --yes and --queue are options: keep them as they are.
cli-add-no-yes = --add vraagt nooit iets, dus --yes is niet nodig. Laat --yes weg, of gebruik --queue om de wachtrij te vervangen.

# --timing, --queue and --add are options: keep them as they are.
cli-timing-queue = --timing werkt alleen met één nummer dat op zichzelf wordt afgespeeld. Laat --timing weg, of laat --queue en --add weg.

# Options are kept as they are.
cli-yes-needs = --yes hoort bij --queue, --favourite of --playlist, om de wachtrij te vervangen zonder te vragen. Voeg er een van toe, of laat --yes weg.
# --next is an option, keep it as it is. { $example } is a command to type, keep it exactly. { $add } is an option.
cli-next-needs = { $flag } hoort bij --favourite of --playlist, om er een als volgende in de wachtrij te zetten. Bijvoorbeeld: { $example }. Voor een bestand of een map zet { $add } het achteraan de wachtrij.

# Options are kept as they are.
cli-timing-one = --timing werkt alleen met één nummer. Laat --timing weg, of geef één bestand.

# Options are kept as they are.
cli-shuffle-needs = --shuffle heeft een map of een afspeellijst (.m3u of .m3u8) nodig. Geef een van die twee, of laat --shuffle weg om dit ene bestand af te spelen.

cli-keep-open = Laat dit venster open zolang het speelt. Ctrl-C stopt het.

cli-timing-never = de speaker had het bestand na 6 seconden nog niet opgevraagd

# { $ms } is a number of milliseconds.
cli-timing-ms = de speaker begon na { $ms } ms met ophalen

# { $name } is a file name. { $url } is a web address.
cli-sharing = { $name } wordt gedeeld op { $url }

cli-share-warning = Iedereen op dit netwerk kan dat adres afspelen zolang dit draait. Ctrl-C stopt het.

# { $example } is a command to type. Keep it exactly as it is.
cli-compare-two = Geef twee bestanden, eerst die van daarvoor en dan die van daarna, of geen om de nieuwste twee te vergelijken. Voorbeeld: { $example }

# Said in --json output after a bug.
cli-bug = sonostune is gestopt door een bug.

# { $url } is a web address. Keep it exactly as it is.
cli-bug-advice = Voer het commando opnieuw uit zonder --json om meer te zien, en meld het op { $url } als het blijft gebeuren.

# Said in --json output. Keep --json as it is.
cli-json-needs-command = --json heeft een commando nodig.

# { $command } is a command to type. Keep it exactly as it is.
cli-json-needs-command-advice = Zeg wat je wilt zien, bijvoorbeeld: { $command }

# Keep --json as it is.
cli-json-not-that = --json werkt niet met dat commando

# Keep --json and auto as they are.
cli-json-not-auto = --json werkt niet met auto op zichzelf

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-album = album

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-artist = artiest

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-playlist = afspeellijst

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-genre = genre

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-composer = componist

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-folder = map

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-radio = radio

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-song = nummer

# What kind of thing a row in a list is. The English word is also used as a value in --json output, which never changes.
kind-music = muziek

# { $one } and { $two } are commands to type. Keep them exactly as they are.
cli-servers-hint = Kijk in een server met zijn nummer of zijn naam: { $one }  of  { $two }

# { $details } is the title, then the artist and the length, apart by two spaces.
cli-music-song = nummer  { $details }

# { $command } is a command to type. Keep it exactly as it is.
cli-music-play-it = Speel het af met: { $command }

# Keep --add and --play as they are.
cli-music-or-add = Of zet het achteraan de wachtrij: gebruik --add in plaats van --play.

# { $title } is the name of a folder.
cli-music-empty = { $title } is leeg.

# { $folder } is the name of the folder that was searched. { $words } is what was searched for.
cli-music-search-none = Niets gevonden voor "{ $words }" in { $folder }. Probeer andere woorden.

# { $count } is a whole number.
cli-items-count = { $count ->
    [one] { $count } onderdeel
   *[other] { $count } onderdelen
  }

# { $shown } and { $total } are whole numbers.
cli-music-truncated = De eerste { $shown } van { $total } worden getoond.

# { $command } is a command to type.
cli-music-try-search = De lijst is langer dan wat hier staat. Zoek erin om er één te vinden, bijvoorbeeld: { $command }

# { $command } is a command to type.
cli-music-search-open = Open er een met zijn id: { $command }

# { $command } is a command to type.
cli-music-search-play = Speel de eerste af met: { $command }

# { $count } is a whole number.
cli-music-skipped = Weggelaten: { $count ->
    [one] { $count } ding
   *[other] { $count } dingen
  } die geen nummers zijn (video of foto's).

# { $command } is a command to type. Keep it exactly as it is.
cli-music-open = Open er een met zijn nummer of zijn naam: { $command }

# { $command } is a command to type. Keep it exactly as it is. --add is an option.
cli-music-play-all = Speel dit alles af: { $command }  (of --add om het achteraan de wachtrij te zetten)

# { $command } is a command to type. Keep it exactly as it is. --id is an option.
cli-library-say-what = Zeg wat er moet spelen: een pad binnen de server, zoals Music/Beatles/1, of --id met het id van een map. Voer { $command } uit om rond te kijken.

cli-queue-changed-asking = De wachtrij veranderde terwijl we ernaar vroegen. Voer het commando opnieuw uit.

# { $server } is the name of a music server.
cli-fetches = De speaker haalt de nummers zelf op bij { $server }, dus je kunt sonostune nu sluiten.

# { $command } is a command to type. Keep it exactly as it is.
cli-no-favourites = Nog geen Sonos-favorieten. Voeg er een toe in de Sonos-app en voer dan { $command } opnieuw uit.

# { $command } is a command to type. Keep it exactly as it is.
cli-no-playlists = Nog geen Sonos-afspeellijsten. Voeg er een toe in de Sonos-app en voer dan { $command } opnieuw uit.

# { $one } and { $two } are commands to type. Keep them exactly as they are.
cli-entries-hint = Speel er een af met zijn nummer of zijn naam: { $one }  of  { $two }

# The answer to "no" to a question.
cli-nothing-changed = Er is niets veranderd.

cli-alarms-none = Geen wekkers.

# { $command } is a command to type. Keep it exactly as it is.
cli-alarms-add = Voeg er een toe met: { $command }

# Shown in the list of alarms for an alarm that is on. Keep it short.
cli-alarm-on = aan

# Shown in the list of alarms for an alarm that is off. Keep it short.
cli-alarm-off = uit

# { $volume } is a number from 0 to 100. Starts with a comma, because it follows what the alarm plays.
cli-alarm-volume = , volume { $volume }

# { $room } is a room name.
cli-alarm-in = in { $room }

# { $count } is a whole number of alarms.
cli-alarms-unreadable = { $count ->
    [one] 1 wekker kon hier niet worden gelezen. Bekijk hem in de Sonos-app.
   *[other] { $count } wekkers konden hier niet worden gelezen. Bekijk ze in de Sonos-app.
  }

# { $command } is a command to type. Keep it exactly as it is.
cli-alarms-footer = De tijden volgen de eigen klok van de speaker. Verander er een met: { $command }

# { $example } is a command to type. Keep it exactly as it is.
cli-queue-name = Geef de afspeellijst een naam, zoals: { $example }

# { $room } is a room name.
cli-queue-already-empty = De wachtrij in { $room } is al leeg.

# { $room } is a room name.
cli-queue-is-empty = De wachtrij in { $room } is leeg.

# { $command } is a command to type. Keep it exactly as it is.
cli-queue-put-songs = Zet er nummers in met: { $command }

# { $room } is a room name. { $tracks } is a number of tracks, for example 12 tracks.
cli-queue-head = Wachtrij in { $room }: { $tracks }

# The marker ">" is put before the track that plays.
cli-queue-marker = > speelt nu.

# { $command } is a command to type. Keep it exactly as it is.
cli-queue-change = Verander hem met: { $command }

cli-seek-negative = Gebruik een tijd vanaf het begin van het nummer, zoals 1:23.

# { $text } is what the person typed.
cli-seek-unreadable = Kon "{ $text }" niet lezen als tijd. Gebruik seconden (83) of minuten en seconden (1:23).

# Said after the number of tracks when the list is played in random order.
cli-shuffled = (door elkaar)

# { $count } is a whole number of tracks. { $room } is a room name.
cli-list-to-play = { $count ->
    [one] 1 nummer
   *[other] { $count } nummers
  } om af te spelen op { $room }

# { $count } is a whole number of tracks. { $together } is a whole sentence naming the rooms that play.
cli-list-to-play-group = { $count ->
    [one] 1 nummer
   *[other] { $count } nummers
  } om af te spelen. { $together }

# { $count } is a whole number of tracks. { $room } is a room name.
cli-queue-to-load = { $count ->
    [one] 1 nummer
   *[other] { $count } nummers
  } voor de wachtrij in { $room }

# n, p and q are keys the person types: keep them. Ctrl-C is a key combination: keep it.
cli-list-help = Typ n en Enter voor het volgende nummer, p voor het vorige, q om te stoppen. Ctrl-C stopt het ook. Laat dit venster open zolang het speelt.

# n, p and q are keys the person types: keep them.
cli-list-help-short = Typ n voor het volgende nummer, p voor het vorige, q om te stoppen.

# q is a key the person types: keep it.
cli-queue-help = Typ q en Enter om te stoppen met het delen van je nummers. Sla nummers over in de Sonos-app.

# --yes and -y are options: keep them as they are.
cli-needs-yes = Hier is een ja voor nodig en er is niemand om het te vragen. Voeg --yes (of -y) toe. sonostune leest geen antwoorden uit een pijp.

# Said after what the command would do. --json, --yes and -y are options: keep them as they are.
cli-json-needs-yes = sonostune stelt geen vragen met --json, dus er is niets veranderd. Wil je doorgaan, voeg dan --yes (of -y) toe.

# { $command } is a command to type. Keep it exactly as it is.
cli-say-what = wat moet ik zeggen? Voeg een paar woorden toe, bijvoorbeeld: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-say-failed = De stem op deze computer kon die tekst niet in spraak omzetten. Probeer kortere woorden, of neem het bericht op als audiobestand en speel dat af met: { $command }

cli-no-temp-folder = kon geen tijdelijke map maken

# --yes is an option: keep it as it is.
cli-ask-first = Meten speelt harde ruis af en er is niemand die zegt dat dat goed is. Voeg --yes toe om dat te zeggen en probeer het opnieuw.

cli-listening-3 = 3 seconden luisteren (er speelt niets)

cli-no-saved-measurements = er zijn nog geen bewaarde metingen

# --secs is an option: keep it. { $min } and { $max } are numbers.
cli-bad-secs = --secs neemt { $min } tot { $max } seconden. Kies een getal in dat bereik en probeer het opnieuw.

# --pairs is an option: keep it. { $min } and { $max } are numbers.
cli-bad-pairs = --pairs neemt { $min } tot { $max } (voor de uitkomst zijn minstens { $min } nodig om zichzelf te controleren). Kies een getal in dat bereik en probeer het opnieuw.

# --force is an option: keep it.
cli-measure-force = (om toch te meten, voeg --force toe)

# Said on two lines. { $secs } and { $noise } are numbers of seconds. { $room } is a room name. { $vol } is a volume.
cli-measure-intro = Dit luistert { $secs } seconden naar de stille kamer en speelt dan ongeveer { $noise } seconden roze ruis (een gelijkmatig gesis)
    af via { $room } op volume { $vol }.

# { $kind } is a key the program picks: switch or levels. Keep the keys. { $name } is the name of a setting. { $first } and { $second } are the two values it is switched between.
cli-measure-switching = { $kind ->
    [levels] Terwijl het speelt, wordt { $name } omgeschakeld tussen { $first } en { $second } en luistert de microfoon van deze computer mee.
   *[switch] Terwijl het speelt, wordt { $name } aan en uit gezet en luistert de microfoon van deze computer mee.
  }

# { $room } is a room name. { $names } is a list of room names.
cli-measure-grouped = { $room } is gegroepeerd met { $names }. De kamer verlaat de groep voor de meting en komt aan het eind weer terug, ook als je stopt. Leidde hij de groep, dan voegen de andere kamers zich weer bij hem, maar de muziek die ze speelden komt misschien niet terug.

# { $name } is the name of the setting the measurement switches.
cli-measure-restores = Het volume, { $name } en de bron worden aan het eind teruggezet. Zet de computer waar je zit en houd de kamer stil.

# Ctrl-C is a key combination: keep it. A space is added after it.
cli-measure-enter = Druk op Enter om te starten, of op Ctrl-C om te annuleren:

# { $command } is a command to type. Keep it exactly as it is.
cli-measure-join-menu = Gebruik het menu erbij in het venster of { $command } om de kamers weer samen te zetten.

# { $room } is a room name. { $how } is a whole sentence saying how to join it again.
cli-measure-out-of-group = { $room } zit misschien nog buiten zijn groep. { $how }

cli-measure-stopping = stoppen en je instellingen terugzetten, een moment

# Ctrl-C is a key combination: keep it.
cli-measure-waiting = de instellingen worden nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.

cli-measure-quitting = gestopt zonder de instellingen terug te zetten

# { $why } is the reason from the computer.
cli-measure-no-ctrlc = Kon Ctrl-C niet instellen, dus de meting kon niet beloven de speaker terug te zetten en is niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.

# { $why } is the reason from the computer.
cli-auto-no-ctrlc = Kon Ctrl-C niet instellen, dus de automatische profielen konden niet beloven het geluid terug te zetten en zijn niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.

cli-auto-stopping = stoppen en het geluid terugzetten, een moment

# Ctrl-C is a key combination: keep it.
cli-auto-waiting = het geluid wordt nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.

cli-auto-quitting = gestopt zonder het geluid terug te zetten

# { $command } is a command to type. Keep it exactly as it is.
cli-auto-none = Nog geen regels. Voeg er een toe, bijvoorbeeld: { $command }

# { $command } is a command to type. Keep it exactly as it is.
cli-auto-none-run = Er zijn nog geen regels. Voeg eerst een regel toe, bijvoorbeeld: { $command }

# { $run } and { $remove } are commands to type. Keep them exactly as they are.
cli-auto-list-footer = De eerste regel die past, wint. Voer { $run } uit om ze te gebruiken. Verwijder er een met { $remove }.

# { $room } is a room name.
cli-auto-header = Automatische profielen voor { $room }. De regels, van eerste tot laatste:

# Ctrl-C is a key combination: keep it.
cli-auto-intro = Elke wissel wordt hier getoond. Ctrl-C stopt het en zet het geluid terug zoals het was voor de eerste wissel.

# { $setting } is the fixed word for a setting, for example sub. { $value } is its value, for example on or 4. Neither changes with the language.
cli-get-value = { $setting } is { $value }

# { $setting } is the fixed word for a setting, for example sub.
cli-get-unknown = { $setting }: de speaker zegt het niet

# { $said } is a whole sentence. { $command } is a command to type. Keep it exactly as it is.
cli-undo-hint = { $said }   ({ $command } zet het terug)

# A short label on the left of the lines of the status and now screens. { $name } is a key the program picks: volume, bass, treble, sub, surround, height, surrounds, music-mode, music-surround, delay, crossover, left-rear, right-rear, loudness, night, speech, light, lock, trueplay, tv-input, playing, source, title, artist, album, time, state, controls or art. Keep the keys and translate only the text after them. Keep each label under 10 characters if you can.
cli-label = { $name ->
    [surrounds] surrounds
    [music-mode] m. achter
    [music-surround] m. niveau
    [delay] tv-vertr.
    [crossover] scheiding
    [left-rear] l. achter
    [right-rear] r. achter
    [volume] volume
    [bass] bas
    [treble] hoge tonen
    [sub] sub
    [surround] surround
    [height] hoogte
    [loudness] loudness
    [night] nacht
    [speech] spraak
    [light] lampje
    [lock] slot
    [trueplay] trueplay
    [tv-input] tv-ingang
    [playing] speelt
    [source] bron
    [title] titel
    [artist] artiest
    [album] album
    [time] tijd
    [state] status
    [battery] batterij
    [controls] bediening
   *[art] hoes
  }

# Shown after the volume when the speaker is muted.
cli-muted = (gedempt)

# Shown as what is playing when nothing is.
cli-nothing = niets

# Shown after what is playing. { $state } is a key the program picks: paused, stopped or transitioning. Keep the keys and translate only the text after them. { $raw } is the speaker's own word for any other state.
cli-transport = { $state ->
    [paused] (gepauzeerd)
    [stopped] (gestopt)
    [transitioning] (overgang)
   *[other] ({ $raw })
  }

# Shown after "state" on the now screen. { $state } is a key the program picks: playing, paused, stopped or starting. Keep the keys and translate only the text after them.
cli-play-state = { $state ->
    [playing] speelt
    [paused] gepauzeerd
    [stopped] gestopt
   *[starting] start
  }

# Shown after "controls" on the now screen when no button works.
cli-no-controls = geen voor deze bron

# The title of the compare screen. Said in capital letters.
cli-compare-title = WAT ER VERANDERDE TUSSEN TWEE METINGEN

# { $when } is a number from the measurement file.
cli-compare-unnamed = meting { $when }

# { $name } is a file name. Keep the spaces so the lines line up.
cli-compare-before = voor    { $name }

# { $name } is a file name. Keep the spaces so the lines line up.
cli-compare-after = na      { $name }

# Said after a band that got louder.
cli-compare-louder = harder

# Said after a band that got quieter.
cli-compare-quieter = zachter

# { $db } is a number of decibels.
cli-compare-wobble = (schommeling ±{ $db })

# { $before } and { $after } are volumes.
cli-compare-volumes = Ze zijn gemeten op volume { $before } en { $after }.

# { $command } is a command to type. Keep it exactly as it is.
cli-compare-explain = Voer { $command } uit om te zien wat de getallen betekenen.

# The title of the chart. Said in capital letters.
cli-curve-title = WAT TRUEPLAY IN JE KAMER VERANDERDE

# The title of the chart for a setting other than Trueplay. { $kind } is a key the program picks: switch or levels. Keep the keys. { $name } is the name of a setting. { $first } and { $second } are the two values.
cli-curve-title-change = { $kind ->
    [levels] Wat { $name } op { $second } in plaats van { $first } veranderde in je kamer
   *[switch] Wat het aanzetten van { $name } veranderde in je kamer
  }

# { $db } is a number of decibels. The signs ◀ │ ▶ and ~ are drawn in the chart: keep them.
cli-curve-legend = daling ◀ │ ▶ stijging, tot { $db } dB, ~ betekent binnen de eigen ruis van de meting

# Said after a band the microphone barely heard.
cli-curve-quiet = te zacht om te zeggen

# { $changed } and { $total } are numbers of bands. { $db } is a number of decibels.
cli-curve-summary = { $changed } van { $total } banden veranderden met meer dan de eigen ruis van de meting (±{ $db } dB, uit twee keer dezelfde instelling spelen)
# { $changed } and { $total } are numbers of bands. { $db } is a number of decibels. Said instead of the line above when the bands that moved are spread out and no more than luck gives.
cli-curve-summary-chance = Geen duidelijke verandering: { $changed } van { $total } banden bewogen met meer dan de eigen ruis van de meting (±{ $db } dB), en dat is te weinig om toeval uit te sluiten. Meet nog een keer: als dezelfde banden weer bewegen, is de verandering echt.

# { $db } is a number of decibels with a sign.
cli-curve-overall = verandering van het totale niveau { $db } dB

cli-curve-overall-note = (weggelaten uit de grafiek zodat je de vorm ziet)

# { $pairs } is a number of pairs. { $secs } is a number of seconds. { $vol } is a volume. { $mic } is the name of the microphone. { $rate } is a number of hertz.
cli-curve-run = { $pairs ->
    [one] 1 paar
   *[other] { $pairs } paren
  } van { $secs } s op volume { $vol }, microfoon: { $mic } op { $rate } Hz

# { $file } is a path.
cli-curve-numbers = de getallen: { $file }

# Shown as the Trueplay state on the status screen when the room has no tuning.
cli-not-tuned = niet afgestemd

## More short texts for the use cases and adapters

# { $room } is a room name.
playback-paused = { $room } op pauze gezet

# { $room } is a room name.
playback-resumed = speelt op { $room }

# { $room } is a room name.
playback-next = volgend nummer op { $room }

# { $room } is a room name.
playback-previous = vorig nummer op { $room }

# { $time } is a time, for example 1:23. { $room } is a room name.
playback-seeked = gesprongen naar { $time } op { $room }

# { $said } is a short answer without a full stop. { $room } is a room name.
playback-with-leader = { $said }. { $room } speelt er samen mee.

# { $room } is a room name.
playmode-shuffle-on = shuffle staat aan in { $room }

# { $room } is a room name.
playmode-shuffle-off = shuffle staat uit in { $room }

# { $repeat } is a key the program picks: off, all or one. Keep the keys and translate only the text after them. { $room } is a room name.
playmode-repeat = { $repeat ->
    [off] herhalen staat uit
    [all] herhalen staat aan voor de hele wachtrij
   *[one] herhalen staat aan voor hetzelfde nummer
  } in { $room }

# { $room } is a room name.
playmode-crossfade-on = crossfade staat aan in { $room }

# { $room } is a room name.
playmode-crossfade-off = crossfade staat uit in { $room }

# { $source } is a key the program picks: tv, line-in, radio, file, stream or spotify. Keep the keys and translate only the text after them.
playmode-not-here = { $source ->
    [tv] De tv-ingang
    [line-in] De line-in
    [radio] Radio
    [file] Een bestand van deze computer
    [stream] Een internetstream
   *[spotify] Spotify
  } heeft geen wachtrij, dus ook geen shuffle, herhalen of crossfade. Start iets uit de wachtrij (een afspeellijst of een album) en probeer het dan opnieuw.

# { $command } is a command to type. Keep it exactly as it is.
playmode-no-queue = Er staat niets in de wachtrij om te shufflen of te herhalen. Zet eerst nummers in de wachtrij (met { $command } zie je die) en probeer het dan opnieuw.

playmode-following = Deze kamer speelt wat een andere kamer speelt, en die kamer antwoordt niet. Kijk of die aanstaat en op je netwerk zit, en probeer het dan opnieuw.

# { $word } is the speaker's own name for its play mode. Keep it exactly as it is.
playmode-odd = De speaker staat in een afspeelstand die sonostune niet kent ({ $word }), dus shuffle en herhalen blijven zoals ze zijn. Verander ze in de Sonos-app.

playmode-refused = De speaker zei nee. Shuffle, herhalen en crossfade werken alleen terwijl de eigen wachtrij van de speaker speelt. Start een afspeellijst of een album uit de wachtrij en probeer het dan opnieuw.

playmode-stuck = De speaker zei ja, maar er veranderde niets. Kijk in de Sonos-app en probeer het dan opnieuw.

# { $word } is wat na het commando is getypt, { $command } is het commando om opnieuw te typen. Laat { $command } zoals het is.
playmode-bad-switch = "{ $word }" is niet te lezen. Typ on of off, bijvoorbeeld: { $command } on
# { $word } is wat na het commando is getypt, { $command } is het commando om opnieuw te typen. Laat { $command } zoals het is.
playmode-bad-repeat = "{ $word }" is niet te lezen. Typ off, all of one, bijvoorbeeld: { $command } all

# { $room } is een kamernaam.
playmode-not-back = { $room } speelt weer de wachtrij, maar shuffle, herhalen of crossfade staan misschien niet meer zoals ze waren. Controleer ze en zet ze opnieuw.

# Said after a move that failed or was not confirmed, when the play modes could not be put back or checked.
playmode-move-check = Shuffle, herhalen of crossfade is tijdens het verplaatsen misschien veranderd. Kijk ze na zodra je weet welke kamer de muziek heeft en de kamers goed staan, en zet terug wat niet klopt.

playmode-recover-check = Shuffle, herhalen en crossfade staan misschien anders dan voorheen. Controleer ze en zet ze opnieuw.

events-closed = gesloten tijdens het aanmelden

events-no-id = de speaker gaf geen aanmeldings-id

events-slow = de speaker deed er te lang over om te antwoorden

speaker-not-in-layout = deze speaker staat niet in de kamerindeling

speaker-other-not-in-layout = die speaker staat niet in de kamerindeling

# The name shown for a folder or song that has no name.
server-no-name = (geen naam)

file-too-many-headers = te veel headers

# { $why } is the reason from the computer.
mic-error = microfoonfout: { $why }

## Check my system

# The report from "Check my system". It is shown to the person first and copied only when they choose. { $version } is the version of sonostune and { $system } is the kind of computer, for example macos, windows or linux.
check-intro = Dit verslag is gemaakt door sonostune { $version } op { $system }. Het laat accountgegevens, serienummers, hardware-id's en het laatste deel van elk netwerkadres weg.
# { $count } is how many rooms were found. A home theatre or a stereo pair is one room. Keep the keys one and other.
check-count-rooms = { $count ->
    [one] We zien één kamer.
   *[other] We zien { $count } kamers.
  }
# Said after check-count-rooms when the rooms have more speakers than there are rooms. { $units } is how many speakers they have, always 2 or more, and { $rooms } how many rooms. Keep the keys one and other.
check-count-units = { $rooms ->
    [one] Er staan { $units } speakers.
   *[other] Samen hebben ze { $units } speakers.
  }
# { $count } is how many speakers answered the search but would not describe themselves. Keep the keys one and other.
check-count-unread = { $count ->
    [one] We konden één speaker niet lezen.
   *[other] We konden { $count } speakers niet lezen.
  }
check-none-seen = We zien geen speakers.
# The line over each room. { $number } is its place in the list and { $room } its name.
check-speaker-named = Kamer { $number }: { $room }
# The same for a speaker that answered the search but would not describe itself, so it has no room name.
check-speaker-unnamed = Speaker { $number }, die we niet konden lezen
# { $model } is the speaker's model, for example Sonos Arc.
check-model = Model: { $model }
# { $software } is the speaker's software version.
check-software = Softwareversie: { $software }
# { $address } is the speaker's network address with its last part hidden, for example 192.168.1.x.
check-address = Adres: { $address }
# Put in the place of an address or an id that is left out of the report.
check-address-hidden = (verborgen)
check-id-hidden = (verborgen)
check-control-yes = Neemt commando's aan: ja.
check-control-upnp-off = Neemt commando's aan: nee. De UPnP-instelling staat uit, dus hij wijst elk commando af. De pagina over problemen oplossen zegt wat die instelling is en waar je hem aanzet: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
check-control-no = Neemt commando's aan: nee. Hij antwoordde niet. Controleer of hij aanstaat en op hetzelfde netwerk zit als deze computer en voer de controle opnieuw uit.
check-reach-yes = Kan naar deze computer sturen: ja. Live-updates en meldingen komen door.
check-reach-no = Kan naar deze computer sturen: nee. Een firewall op deze computer blokkeert het misschien. Sta sonostune toe in je firewall en voer de controle opnieuw uit.
check-reach-failed = Kan naar deze computer sturen: we konden het niet controleren. Voer de controle opnieuw uit.
check-reach-not-checked = Kan naar deze computer sturen: niet gecontroleerd, omdat hij geen commando's aanneemt.
# Connection of a speaker. { $signal } is a fixed key: good, fair or weak. Keep the keys.
check-connection-wifi-signal = { $signal ->
    [good] Verbinding: wifi. Het signaal is goed.
    [fair] Verbinding: wifi. Het signaal is redelijk.
   *[weak] Verbinding: wifi. Het signaal is zwak. De speaker en de router dichter bij elkaar zetten kan helpen.
  }
check-connection-wifi = Verbinding: wifi.
check-connection-cable = Verbinding: netwerkkabel.
# Said of the left speaker of a stereo pair when the other speaker is connected in a different way. { $this } is a fixed key for how this speaker is connected: wifi or cable. Keep the keys.
check-pair-differs = { $this ->
    [wifi] De andere speaker van dit paar zit op een netwerkkabel en deze op wifi. Valt het geluid weg, zet ze dan allebei op dezelfde soort verbinding.
   *[cable] De andere speaker van dit paar zit op wifi en deze op een netwerkkabel. Valt het geluid weg, zet ze dan allebei op dezelfde soort verbinding.
  }
# The setup is the rooms, stereo pairs, surround speakers and subs.
check-setup-first = We hebben een notitie bewaard van je kamers, paren, subs en surroundspeakers. De volgende controle zegt of ze veranderen.
# { $when } is a date and time, for example 2026-12-09 19:30:00. It is the last time the setup was as it was before.
check-setup-changed = Je opstelling is veranderd. Op { $when } was hij voor het laatst zoals eerder. Dit is er anders:
# { $room } is a room name. Each of the next messages is one list item.
check-setup-room-gone = { $room } is er niet meer. Controleer of hij aanstaat en verbonden is met je netwerk.
check-setup-room-new = { $room } is nieuw.
# Names a room when two rooms have the same name and sit on one network. { $room } is the room's name, { $last } the last number of its address.
check-setup-room-ending = { $room } (adres eindigt op { $last })
# Names a room that is gone when another room has the same name. { $room } is the room's name, { $address } the address it had when it was last seen.
check-setup-room-last-known = { $room } (laatst bekende adres { $address })
check-setup-pair-gone = Het stereopaar in { $room } is uit elkaar gegaan. Controleer beide speakers en zet ze in de Sonos-app weer bij elkaar.
check-setup-pair-new = { $room } is nu een stereopaar.
check-setup-surrounds-gone = De surroundspeakers van { $room } zijn weg. Controleer of ze in het stopcontact zitten en aanstaan.
check-setup-surrounds-new = { $room } heeft nu surroundspeakers. Heb je hiervoor eerder een Trueplay-afstelling bewaard, doe Trueplay dan opnieuw in de Sonos-app, want de oude past misschien niet meer met de surroundspeakers.
check-setup-sub-gone = De sub van { $room } is weg. Controleer of hij in het stopcontact zit en aanstaat.
check-setup-sub-new = { $room } heeft nu een sub.
# { $rooms } is the names of the rooms whose UPnP setting is off, for example "Den and Attic".
check-setup-upnp-off = We hebben je opstelling niet vergeleken, omdat de UPnP-instelling van { $rooms } uit staat. Zet hem aan in de Sonos-app en voer de controle opnieuw uit. De pagina over problemen oplossen zegt waar: https://github.com/nijkampr/sonostune/blob/main/docs/troubleshooting.md#if-the-speaker-is-found-but-sonostune-says-upnp-is-off
check-setup-not-compared = We hebben je opstelling niet vergeleken met de vorige controle, omdat een speaker niet antwoordde. Voer de controle opnieuw uit als elke speaker aanstaat.
# { $why } is the reason, a whole sentence that says what to do.
check-setup-not-kept = We konden geen notitie van je opstelling bewaren voor de volgende controle. { $why }

check-pair-stereo = Onderdeel van een stereopaar.
check-pair-sub = Heeft een sub.
check-pair-surrounds = Heeft surroundspeakers.
# { $rooms } is the names of the other rooms in the same group, for example "Kitchen and Den".
check-pair-group = Speelt samen met { $rooms }.
# { $job } is a key the program picks: front, front-left, front-right, left-rear, right-rear, rears, sub, pair-left, pair-right or unknown. Keep the keys and translate only the text after them. Each is a label for one speaker's job in its room, shown before a colon. "front" is a speaker that plays both the left and the right of the front, such as a soundbar. "unknown" is a job we have no name for.
layout-job = { $job ->
    [front] Voorspeaker, links en rechts
    [front-left] Voorspeaker, alleen links
    [front-right] Voorspeaker, alleen rechts
    [left-rear] Linker achterspeaker
    [right-rear] Rechter achterspeaker
    [rears] Achterspeakers, links en rechts
    [sub] Sub
    [pair-left] Linkerspeaker van het paar
    [pair-right] Rechterspeaker van het paar
   *[unknown] Een taak die sonostune niet kent
  }
# Heading over the list of speakers in a room, in the system check. Each speaker follows on its own line.
check-layout-heading = Wat elke speaker in deze kamer doet:
# { $title } is a label for one speaker's job. { $model } is the speaker's model name, for example "Sonos Sub".
check-layout-seat = { $title }: { $model }
# { $title } is a label for one speaker's job. Said when the speaker did not tell its model.
check-layout-no-model = { $title }: een Sonos-speaker
# { $title } is a label for one speaker's job. Said when the room's own map names this speaker but the room's layout does not list it. Something about the room changed, or the speaker was taken out of it.
check-layout-missing = { $title }: nu niet gevonden. Kijk in de Sonos-app of hij nog bij deze kamer hoort en doe de controle dan opnieuw.
# { $title } is a label for one speaker's job. Said when the room's layout lists this speaker with an address but it does not answer there. It may be off, unplugged or out of reach.
check-layout-silent = { $title }: hij antwoordt niet. Kijk of hij aan staat en op hetzelfde netwerk zit en doe de controle dan opnieuw.
# Said when the room's layout could not be read from the network at that moment. Nothing is known about the speakers of the room.
check-layout-not-read = Wat elke speaker in deze kamer doet, kon net niet worden gelezen, dus er wordt niets over gezegd. Doe de controle over een minuut opnieuw.
# Said when the speaker's list of who plays what could not be understood.
check-layout-unreadable = Wat elke speaker in deze kamer doet, kon niet worden gelezen. Doe de controle over een minuut opnieuw. Blijft het zo, kopieer dan dit rapport in je vraag om hulp.
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made, for example 2026-12-09 19:30:00. Said before the list of what is different from the backup.
check-layout-compared = Vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }:
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made. Said when a room with more than one speaker matches the backup.
check-layout-same = De speakers doen dezelfde taken als in { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }.
# The same as the message above, for a speaker that is alone in its room. { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them.
check-layout-same-alone = Deze speaker doet dezelfde taak als in { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }.
# { $known } is a key the program picks: both, file, when or none. Keep the keys and translate only the text after them. { $file } is the name of the backup file and { $when } is when it was made. Said when the backup could not be read. { $command } is a command to type: keep it exactly as it is.
check-backup-unreadable = We hebben je speakers niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, want het bestand kon niet worden gelezen. Het kan beschadigd zijn, of gemaakt door een nieuwere sonostune. Maak een nieuwe back-up met { $command } en doe de controle dan opnieuw.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when no speaker was found or none answered, so nothing was compared.
check-backup-no-answer = We hebben je speakers niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, omdat geen enkele speaker antwoordde. Kijk of je speakers aan staan en op hetzelfde netwerk zitten als deze computer en doe de controle dan opnieuw.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when speakers were found but none takes commands (for example their UPnP setting is off). The advice for each speaker is in the report above this line.
check-backup-no-commands = We hebben je speakers niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, omdat geen van de speakers die we vonden opdrachten aanneemt. Volg het advies hierboven bij elke speaker en doe de controle dan opnieuw.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when none of the rooms the check sees is in the backup.
check-backup-no-rooms = We hebben je speakers niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, want geen van de kamers die we nu zien staat erin. Kijk of het de back-up van dit huis is.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said when the backup does not say who plays which job. { $command } is a command to type: keep it exactly as it is.
check-backup-no-layout = We hebben je speakers niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, want er staat niet in welke speaker welke taak heeft. Maak een nieuwe back-up met { $command }, dan kan de volgende controle vergelijken.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker that takes no commands when the other rooms were compared with the backup. The advice for the speaker is above this line.
check-room-not-compared = Deze speaker is niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, omdat hij geen opdrachten aanneemt. Volg het advies hierboven en doe de controle dan opnieuw.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker that answers when other rooms were compared but the backup does not say who plays which job in this room. { $command } is a command to type: keep it exactly as it is.
check-room-no-layout = Deze speaker is niet vergeleken met { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, omdat er in de back-up niet staat welke speaker welke taak heeft in deze kamer. Maak een nieuwe back-up met { $command }, dan kan de volgende controle vergelijken.
# { $known }, { $file } and { $when } say which backup it is, as in check-layout-compared. Said under a speaker when other rooms were compared but this speaker's room is not in the backup at all. { $command } is a command to type: keep it exactly as it is.
check-room-not-in-backup = De kamer van deze speaker staat niet in { $known ->
    [both] je back-up { $file } van { $when }
    [file] je back-up { $file }
    [when] je back-up van { $when }
   *[none] je back-up
  }, dus er was niets om mee te vergelijken. Wil je deze kamer er de volgende keer bij hebben, maak dan een nieuwe back-up met { $command }.
# { $title } is a label for one speaker's job. Said about a speaker that is in the backup but is not part of the room's layout now.
layout-diff-gone = { $title }: deze hoorde in de back-up bij deze kamer. Nu niet meer. Kijk eerst of hij is aangesloten en aanstaat. Heb je hem niet met opzet weggehaald, voeg hem dan in de Sonos-app weer toe aan de kamer.
# { $title } is a label for one speaker's job. Said about a speaker that is part of the room now but was not in the backup.
layout-diff-added = { $title }: deze speaker hoorde in de back-up niet bij deze kamer.
# { $kind } is a key the program picks: rears, pair, front or other. Keep the keys and translate only the text after them. Said when two speakers traded jobs since the backup.
layout-diff-swapped = { $kind ->
    [rears] De linker en de rechter achterspeaker zijn sinds de back-up van plaats gewisseld.
    [pair] De linker en de rechter speaker van het paar zijn sinds de back-up van plaats gewisseld.
    [front] De linker en de rechter voorspeaker zijn sinds de back-up van plaats gewisseld.
   *[other] Twee speakers hebben sinds de back-up van taak gewisseld.
  } Wil je dat niet, wissel ze dan in de Sonos-app terug.
# { $was } and { $now } are labels for one speaker's job, before and now.
layout-diff-changed = Een speaker die in de back-up "{ $was }" was, is nu "{ $now }".
check-file-server = Een bestand van deze computer afspelen is niet geprobeerd, want dat maakt geluid op de speaker. Wil je dat proberen op de opdrachtregel, voer dan { $command } uit als je klaar bent voor het lawaai.
check-tried-heading = Wat we probeerden:
check-tried-search = We vroegen elk apparaat op het netwerk welke Sonos-speakers zijn en luisterden 3 seconden.
# { $count } is how many network connections of this computer we asked from. { $sources } is their addresses with the last part hidden. Keep the keys one and other.
check-tried-sources = { $count ->
    [one] We vroegen vanaf { $count } netwerkverbinding van deze computer: { $sources }.
   *[other] We vroegen vanaf { $count } netwerkverbindingen van deze computer: { $sources }.
  }
check-tried-sources-unknown = We konden de lijst met netwerkverbindingen van deze computer niet lezen, dus we vroegen vanaf degene die het systeem koos.
check-tried-failed = Het zoeken kon niet beginnen op deze computer. Controleer of sonostune het netwerk mag gebruiken en voer de controle opnieuw uit.
check-tried-nothing-answered = Geen enkele Sonos-speaker antwoordde.
# { $count } is how many Sonos speakers answered the search but could not be used. Keep the keys one and other.
check-tried-answered = { $count ->
    [one] Eén Sonos-speaker antwoordde, maar we konden hem niet gebruiken.
   *[other] { $count } Sonos-speakers antwoordden, maar we konden ze niet gebruiken.
  }
check-vpn = Er staat misschien een VPN aan. Een VPN houdt deze computer gescheiden van de speakers. Zet hem uit en voer de controle opnieuw uit.
check-hints-heading = Wat je kunt controleren:
# The five hints that follow are list items. The part { "  * " } is a bullet with two spaces before it: keep it at the start.
check-hint-on = { "  * " }Zit de speaker in het stopcontact en staat hij aan?
check-hint-network = { "  * " }Zit deze computer op hetzelfde wifi- of kabelnetwerk als de speaker? Een gastnetwerk of een VPN houdt ze uit elkaar.
check-hint-mac = { "  * " }Mag sonostune op een Mac rondkijken op je netwerk? Dat is een privacyinstelling: Systeeminstellingen > Privacy en beveiliging > Lokaal netwerk (of sta de terminal-app toe waarmee je het startte).
check-hint-firewall = { "  * " }Zit er een firewall in de weg? Kies op Windows Toestaan als Windows erom vraagt, of sta sonostune toe onder Windows-beveiliging > Firewall en netwerkbeveiliging > Een app toestaan via de firewall. Sta op Linux verkeer van je thuisnetwerk toe in je firewall.
# { $command } is a command to type. Keep it exactly as it is.
check-hint-address = { "  * " }Of geef het adres van de speaker, bijvoorbeeld 192.168.1.20. De Sonos-app toont het onder Instellingen > Systeem > Over mijn systeem. Voer in een terminal { $command } uit. Kies in het venster "terug" en typ het adres in het vak onder het probleem.

# The title of the window page that shows the report.
window-check-title = Controleer mijn systeem
window-check-working = Je speakers worden bekeken. Dat duurt een paar seconden.
window-check-hint = Dit is wat er gekopieerd zou worden. Er verlaat niets deze computer totdat je "verslag kopiëren" kiest.
window-check-copy = verslag kopiëren
# The button under the stats for nerds, and what is said when the clipboard did not take them. The report above them has a copy button of its own.
window-check-nerds-copy = cijfers kopiëren
window-check-nerds-not-copied = De cijfers konden niet worden gekopieerd. Tik op "cijfers kopiëren" om het nog eens te proberen.
window-check-copied = Gekopieerd. Plak het waar je om hulp vraagt.
window-check-back = terug
window-check-open = controleer mijn systeem
window-check-open-tip = Kijk wat sonostune kan vinden en kopieer een verslag om hulp te vragen.
# Shown when the check could not finish, for example because its thread stopped.
window-check-failed = De controle werd niet afgemaakt. Kies "terug" en probeer "controleer mijn systeem" nog eens.

# { $command } is a command to type. Keep it exactly as it is.
cli-check-tip = Weet je niet wat er mis is? Voer { $command } uit om te zien wat we probeerden. Het maakt een verslag dat je kunt kopiëren, zonder accountgegevens of volledige adressen.
cli-check-working = Je speakers worden bekeken. Dat duurt een paar seconden.

## The phone's widget and quick settings tile (android/src/bridge.rs)

# Said when the widget or the tile is used before a room was ever picked in the app.
widget-no-speaker = Nog geen kamer gekozen. Open sonostune één keer, kies een kamer en probeer het opnieuw.

# The widget sent a command this version doesn't know. A bug, so the advice is to update.
widget-unknown-command = De widget vroeg iets wat sonostune niet kent. Werk sonostune bij en probeer het opnieuw.

# { $name } is the name of a setting, for example "volume".
control-cant-toggle = { $name } heeft geen aan-uitschakelaar om om te zetten.

# { $room } is the name of the room the app kept as the last one used.
widget-room-changed = De speaker die antwoordt waar { $room } vroeger was, is nu een andere kamer. Open sonostune en kies je kamer opnieuw.

# Said when the widget or the tile pressed Play but the room was already playing, so nothing was sent.
widget-already-playing = Het speelt al, dus er is niets verstuurd.

# Said when the widget or the tile pressed Pause but the room was not playing, so nothing was sent.
widget-not-playing = Het speelt niet, dus er is niets op pauze gezet.

# { $limit } is the level, 1 to 100, that the person set as the most the phone's volume keys may reach.
widget-at-limit = Het volume staat op de grens die je voor de volumetoetsen instelde ({ $limit }). Zet de grens hoger of uit in de sonostune-app om harder te gaan.

# { $name } is the name of a setting, for example "night sound". Said when a widget button would switch it on but it is on already.
widget-already-on = { $name } staat al aan, dus er is niets veranderd.

# { $name } is the name of a setting, for example "night sound". Said when a widget button would switch it off but it is off already.
widget-already-off = { $name } staat al uit, dus er is niets veranderd.

# Said when a room plays together with another, a button needs the state of the room that leads, and that room didn't answer. Nothing was sent.
playback-leader-unreadable = Kon de kamer die de groep leidt niet lezen, dus er is niets verstuurd. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit en probeer het opnieuw.

## Use cases: clock rules with the app closed (src/app/clock.rs, #88)

clock-nothing = Er is nu niets te doen voor de tijdregels.
clock-past = De tijd van die regel is voorbij, dus er is niets veranderd.
clock-away = Kon de speaker niet bereiken, dus een tijdregel is niet uitgevoerd. Hij blijft bewaard. Open sonostune thuis om hem nu toe te passen of over te slaan.
# Said to the phone app when it asks for a minute of the day that does not exist. This should not happen in practice.
clock-bad-minute = Dat is geen tijdstip van de dag. Open sonostune opnieuw en probeer het nog eens.
clock-busy = Een andere sonostune gebruikt deze kamer, dus een tijdregel is niet uitgevoerd. Hij blijft bewaard. Open sonostune om hem nu toe te passen of over te slaan.
# { $why } is the reason.
clock-cant-keep = We konden hier geen notitie van bewaren: { $why } Maak ruimte vrij op de telefoon en open dan sonostune.
clock-cant-read = Kon niet lezen wat de tijdregels deden: { $why } Er is niets veranderd.
clock-skipped = Overgeslagen. Die regel wordt weer uitgevoerd op zijn volgende tijd.
# { $time } is a time like 21:00. { $rule } is a rule in words.
clock-missed-away = Om { $time } was de speaker buiten bereik, dus dit is niet uitgevoerd: { $rule }
clock-missed-busy = Om { $time } gebruikte een andere sonostune de kamer, dus dit is niet uitgevoerd: { $rule }

## The window: clock rules on a phone

window-clock-title = Tijdregels
window-clock-where = Tijdregels werken uit zichzelf zolang de telefoon thuis is, ook met de app dicht. Sonostune op een computer of als achtergronddienst is de andere manier.
window-clock-only = Alleen regels met een tijd en zonder bron (any) werken met de app dicht. Regels voor de tv of muziek hebben de app open nodig, of een computer.
window-clock-exact = De telefoon voert ze op de minuut uit.
window-clock-late = "Wekkers en herinneringen" staat uit voor sonostune, dus een regel kan tot een uur te laat worden uitgevoerd. Zet het aan in de instellingen van de telefoon om ze op de minuut uit te voeren.
window-clock-none = Nog geen tijdregels. Voeg hieronder een toe.
window-clock-add = tijdregel toevoegen
window-clock-add-tip = Zet elke dag tussen de twee tijden het profiel aan. Aan het eind komt het geluid van daarvoor terug.
window-clock-need-times = Vul beide tijden in, zoals 21:00 en 23:00.
window-clock-missed = Gemist terwijl de telefoon weg was
window-clock-apply-now = nu toepassen
window-clock-skip = overslaan
window-clock-over = De tijd is voorbij.
window-clock-dismiss = begrepen

# The one room of the demo, a made-up speaker.
demo-room-name = Demokamer
# Said at the top of every command in the demo (sonostune --demo).
demo-banner = DEMO: een verzonnen speaker. Er wordt niets naar een echte speaker gestuurd en niets bewaard.
# Said when something in the demo tries to reach the network.
demo-no-network = De demo gebruikt het netwerk nooit. Sluit hem af en start sonostune zonder --demo om je speaker te gebruiken.
# { $name } is a setting, for example "sub".
demo-not-on-this-speaker = De demospeaker heeft geen { $name }, net als sommige echte. Probeer een andere instelling.
demo-no-sound = De demo speelt geen geluid. Start sonostune zonder --demo om op je speaker af te spelen.
demo-one-room = De demo heeft maar één kamer, dus er is niets om te groeperen.
# { $command } is a command to type, for example "sonostune --demo status".
demo-not-here = Dat zit niet in de demo. Probeer { $command }. Start sonostune zonder --demo voor al het andere.
# Said under the made-up result of "sonostune --demo measure".
demo-measure-note = Deze uitkomst is verzonnen. Er speelde niets en er is geen microfoon gebruikt. Een echte meting op je speaker ziet er zo uit, met je eigen getallen.
# The heading of the made-up result in the demo.
demo-measure-title = EEN VERZONNEN METING (DEMO)

# The name of the microphone in the made-up result of the demo.
demo-mic-name = Demomicrofoon

# Said when an alarm of the demo can't be found.
demo-no-alarm = Die wekker zit niet meer in de demo. Bekijk de lijst opnieuw.

# Said in the window while the demo makes up a measurement.
demo-measure-working = Er wordt een meting verzonnen. Er speelt niets en er luistert niets.

# Said when the demo's made-up measurement is stopped.
demo-measure-stopped = Gestopt. Er is niets afgespeeld. Druk nog een keer op de knop om de verzonnen uitkomst te zien.

# Said in the demo when a test without a change is asked for: the demo plays and listens to nothing.
demo-no-null-test = De demo speelt geen ruis en heeft geen microfoon, dus een test zonder verandering heeft niets te tonen. Gebruik hem op je eigen speaker.

# Shown at the top of every screen of the demo window.
window-demo-banner = DEMO: een verzonnen speaker. Er wordt niets gezocht of verstuurd en niets bewaard. Sluit het venster om de demo te verlaten.
# Said on the "no speaker found" screen, above the button that starts the demo.
window-try-demo-intro = Nog geen speaker? Je kunt eerst rondkijken op een verzonnen speaker.
# The button on the "no speaker found" screen that starts the demo.
window-try-demo = probeer het zonder speaker
# What the button says when the pointer rests on it.
window-try-demo-tip = Opent het venster op een verzonnen speaker. Er wordt niets gezocht of verstuurd en niets bewaard. Sluit het venster om de demo te verlaten.

# Said in the demo when there is nothing in the queue to play, or the TV is the source.
demo-nothing-queued = Er staat niets in de wachtrij om dat mee te doen. Druk op afspelen bij een nummer in de wachtrij, of kies eerst de wachtrij als bron.

# Said in the demo when the queue changed since the window last looked.
demo-queue-changed = De wachtrij is ondertussen veranderd. Bekijk de lijst opnieuw en probeer het nog eens.

# Said in the demo when a track number is not in the queue.
demo-no-such-track = Dat nummer staat niet in de wachtrij. Bekijk de lijst opnieuw en probeer het nog eens.

# Said in the demo when --room was given: the demo has one room.
demo-room-ignored = De demo heeft één kamer, dus --room wordt genegeerd.

# Watch for speakers that drop off (sonostune check --watch).
# { $count } is how many speakers. { $every } is how many seconds between looks. { $zone } is the time zone as an offset from UTC, for example UTC+01:00.
dropoff-start = { $count ->
    [one] Eén speaker wordt in de gaten gehouden. Hij wordt elke { $every } seconden gevraagd. Er verandert niets en er speelt niets. Druk op Ctrl-C om te stoppen en het overzicht te zien. Druk er twee keer op om te stoppen zonder overzicht. Tijden zijn lokaal, { $zone }.
   *[other] { $count } speakers worden in de gaten gehouden. Elke speaker wordt elke { $every } seconden gevraagd. Er verandert niets en er speelt niets. Druk op Ctrl-C om te stoppen en het overzicht te zien. Druk er twee keer op om te stoppen zonder overzicht. Tijden zijn lokaal, { $zone }.
  }
# { $command } is a command to type. Keep it exactly as it is.
dropoff-none = Geen enkele speaker antwoordde, dus er valt niets in de gaten te houden. Zorg dat de speakers aanstaan en op hetzelfde netwerk zitten als deze computer en probeer het opnieuw. Voer { $command } uit om te zien wat we probeerden.
# Said when Ctrl-C can't be caught. { $why } is the reason.
dropoff-no-ctrlc = Kon Ctrl-C niet instellen om het in de gaten houden te stoppen ({ $why }). Er is niets gestart. Probeer het opnieuw vanuit een nieuw terminalvenster.
# The name of a speaker that did not give one.
dropoff-unnamed = Een speaker
# { $count } is a whole number.
dropoff-hours = { $count ->
    [one] { $count } uur
   *[other] { $count } uur
  }
dropoff-minutes = { $count ->
    [one] { $count } minuut
   *[other] { $count } minuten
  }
dropoff-seconds = { $count ->
    [one] { $count } seconde
   *[other] { $count } seconden
  }
# { $room } is a room name. { $time } is a date and time. { $link } is a key the program picks: wifi, cable or unknown. Keep the keys.
dropoff-gone = { $link ->
    [wifi] { $room } antwoordde om { $time } niet meer. Hij zit op wifi.
    [cable] { $room } antwoordde om { $time } niet meer. Hij zit op een kabel.
   *[unknown] { $room } antwoordde om { $time } niet meer.
  }
# { $from } and { $to } are dates and times. { $length } is how long, for example 3 minutes 30 seconds.
dropoff-back = { $link ->
    [wifi] { $room } is terug om { $to }. Hij was weg vanaf { $from }, gedurende { $length }. Hij zit op wifi.
    [cable] { $room } is terug om { $to }. Hij was weg vanaf { $from }, gedurende { $length }. Hij zit op een kabel.
   *[unknown] { $room } is terug om { $to }. Hij was weg vanaf { $from }, gedurende { $length }.
  }
# { $version } is the sonostune version and { $system } the operating system.
dropoff-intro = Dit overzicht is gemaakt door sonostune { $version } op { $system }. Er staan geen accountgegevens, serienummers, hardware-id's of netwerkadressen in.
dropoff-span = { $count ->
    [one] Eén speaker in de gaten gehouden van { $from } tot { $to } ({ $length }), met een vraag elke { $every } seconden:
   *[other] { $count } speakers in de gaten gehouden van { $from } tot { $to } ({ $length }), met een vraag elke { $every } seconden:
  }
dropoff-quiet = Elke speaker antwoordde de hele tijd.
dropoff-gaps = { $count ->
    [one] Eén speaker hield één keer op met antwoorden:
   *[other] Een speaker hield { $count } keer op met antwoorden:
  }
dropoff-gap = { $link ->
    [wifi] { $room }: weg van { $from } tot { $to } ({ $length }), op wifi.
    [cable] { $room }: weg van { $from } tot { $to } ({ $length }), op een kabel.
   *[unknown] { $room }: weg van { $from } tot { $to } ({ $length }).
  }
dropoff-gap-open = { $link ->
    [wifi] { $room }: weg sinds { $from } en antwoordde nog steeds niet toen het in de gaten houden eindigde ({ $length }), op wifi.
    [cable] { $room }: weg sinds { $from } en antwoordde nog steeds niet toen het in de gaten houden eindigde ({ $length }), op een kabel.
   *[unknown] { $room }: weg sinds { $from } en antwoordde nog steeds niet toen het in de gaten houden eindigde ({ $length }).
  }
# This computer went to sleep or was switched off for a while. { $from } and { $to } are dates and times.
dropoff-pause = Deze computer sliep of stond uit van { $from } tot { $to } ({ $length }). In die tijd is er niets in de gaten gehouden.
# { $count } is how many missed answers in a row. { $every } is how many seconds between looks.
dropoff-note = Een speaker telt pas als weg nadat hij { $count } antwoorden achter elkaar mist, en de tijden zijn nauwkeurig tot ongeveer { $every } seconden. Tijden zijn de klok van deze computer.
# { $count } is how many speakers. { $list } is their addresses with the last part hidden, for example 192.168.1.x.
dropoff-not-watched = { $count ->
    [one] Eén speaker antwoordde op het zoeken maar niet op onze vraag, dus hij wordt niet in de gaten gehouden: { $list }. Start het in de gaten houden opnieuw als hij terug is.
   *[other] { $count } speakers antwoordden op het zoeken maar niet op onze vraag, dus ze worden niet in de gaten gehouden: { $list }. Start het in de gaten houden opnieuw als ze terug zijn.
  }
# Added to a gap when this computer went to sleep in the middle of it.
dropoff-gap-slept = (deze computer sliep tijdens deze onderbreking)
# Added when every watched speaker was gone at the same time.
dropoff-together = Elke speaker was tegelijk weg. Dat wijst op deze computer of de router, niet op de speakers.

## Sharing a profile as a text (src/domain/share.rs, src/app/share.rs)

share-not-ours = Die tekst is geen sonostune-profiel. Kopieer de hele tekst die met sonostune1: begint en probeer het opnieuw.
share-newer = Dat profiel is gemaakt door een nieuwere sonostune. Werk sonostune bij en probeer het opnieuw.
share-too-long = Die tekst is te lang voor een profiel. Kopieer alleen de profieltekst, van sonostune1: tot het eind, en probeer het opnieuw.
share-damaged = Die profieltekst is beschadigd of afgekapt. Vraag er opnieuw om, kopieer alles en probeer het opnieuw.
share-empty = Dat profiel bevat geen geluidsinstellingen. Vraag om een nieuwe kopie en probeer het opnieuw.
# { $name } is the name of a profile.
share-nothing-to-share = Er staat niets in '{ $name }' om te delen.
share-needs-name = Dat profiel heeft geen naam die sonostune kan gebruiken. Geef het er een en importeer het opnieuw (met --name op de opdrachtregel, of het naamvak in het venster).
share-name-taken = Je hebt al een profiel dat '{ $name }' heet. Importeer het opnieuw onder een andere naam (met --name op de opdrachtregel, of het naamvak in het venster).
# { $command } is the command that applies the profile.
share-imported = '{ $name }' is bewaard. Het stelt { $sets } in. Pas het toe met: { $command }
# { $sets } is a list like "bass 2, sub 4". { $skipped } is a list of settings this room doesn't have (the same kind of list). { $command } is the command that applies the profile.
share-imported-skipped = '{ $name }' is bewaard. Het stelt { $sets } in. Weggelaten, omdat deze kamer ze niet heeft: { $skipped }. Pas het toe met: { $command }
# { $command } is the command that applies the profile.
share-imported-unchecked = '{ $name }' is bewaard. Het stelt { $sets } in. De kamer kon niet worden gecontroleerd, dus het is niet bekend wat er wordt weggelaten. Instellingen die een speaker niet heeft, worden overgeslagen als je het toepast. Pas het toe met: { $command }
# { $room } is the room that was typed. { $command } is the command that applies the profile.
share-imported-no-room = '{ $name }' is bewaard. Het stelt { $sets } in. Er is geen kamer gevonden die { $room } heet, dus er is niets gecontroleerd. Controleer de naam met: sonostune rooms. Pas het toe met: { $command }
share-imported-nothing = '{ $name }' is bewaard. Deze kamer heeft geen van de instellingen ervan, dus toepassen verandert hier niets. Probeer het op een kamer die ze wel heeft.

qr-too-long = Dat profiel is te lang voor een code. Stuur de tekst ervan.

window-share-title = profiel delen (kopieert de tekst en toont een code)
window-phone-share-title = Een profiel delen
window-share-tip = Kopieer dit profiel als tekst die je naar iemand kunt sturen
# { $name } is the name of a profile.
window-share-copied = '{ $name }' is gekopieerd. Plak het in een bericht, of in sonostune op een andere computer of telefoon.
window-share-paste-hint = plak een gedeeld profiel
window-share-name-hint = naam (als je een andere wilt)
window-share-import = importeren

# { $name } is the name of a profile.
cli-share-qr = Scan dit met de camera van de telefoon. Op een telefoon met de sonostune-app voor Android opent het sonostune en vraagt het eerst of '{ $name }' bewaard mag worden. Er verandert niets op een speaker.

# Said when the terminal has no colours, so the code is drawn light on dark.
cli-share-qr-dark = De code is getekend voor een terminal met een donkere achtergrond. Is die van jou licht, dan lukt scannen misschien niet: gebruik een donkere, of stuur de tekst.

# { $name } is the name of a profile.
window-share-code = Scan deze code met de camera van de telefoon om '{ $name }' te bewaren. Dit werkt met de sonostune-app voor Android op de telefoon, die eerst vraagt voor hij iets bewaart.

window-share-code-small = Hier is geen ruimte om de code groot genoeg te tekenen voor een telefoon. Maak het venster breder, of stuur de tekst.

# What a screen reader says for the picture of the code.
window-share-code-label = code van het gedeelde profiel, om met een telefoon te scannen

## Pausing every room, and starting them again

# { $rooms } is a list of room names, for example "Kitchen and Den".
everywhere-paused = { $rooms } op pauze gezet.

# { $rooms } is a list of room names.
everywhere-tv-left = Met rust gelaten, omdat een tv niet op pauze kan: { $rooms }.

# { $rooms } is a list of room names.
everywhere-no-pause-left = Met rust gelaten, omdat wat daar speelt niet op pauze kan: { $rooms }.

# { $rooms } is a list of room names.
everywhere-resumed = Speelt weer op { $rooms }.

# { $rooms } is a list of room names.
everywhere-changed = Met rust gelaten, omdat iemand het sindsdien heeft gestart of veranderd: { $rooms }.

everywhere-nothing = Er speelt niets, dus er valt niets op pauze te zetten.

# { $command } is a command to type.
everywhere-resume-nothing = Ik heb niets op pauze gezet, dus er valt niets te hervatten. Voer eerst { $command } uit.

# { $room } is a room name.
everywhere-cant-reach = Kon { $room } niet bereiken, dus hij speelt misschien nog. Controleer of hij aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $room } is a room name.
everywhere-cant-reach-resume = Kon { $room } niet bereiken om hem weer te starten. Controleer of hij aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.

# { $room } is a room name. { $why } is what the speaker said, in words.
everywhere-room-failed = { $room }: { $why }

# { $room } is a room name.
everywhere-internal = Er ging iets mis in sonostune bij { $room }. Controleer het in de Sonos-app en probeer het opnieuw.

# { $why } is a short reason from the computer.
everywhere-cant-remember = Op pauze gezet, maar kon niet bewaren welke kamers, dus hervatten weet ze niet ({ $why }). Start die kamers opnieuw vanuit de Sonos-app of het venster.

# { $why } is a short reason from the computer.
everywhere-cant-forget = Weer gestart, maar kon de notitie van kamers op pauze niet bijwerken ({ $why }). Hervatten opnieuw uitvoeren is veilig: kamers die al spelen, blijven met rust.

everywhere-some-failed = Niet elke kamer is op pauze gezet. Controleer de kamers die hierboven staan en voer het opnieuw uit.

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-paused-cant-read = kan { $file } niet lezen ({ $why }). Hervatten weet niet welke kamers op pauze stonden. Verwijder dat bestand en start die kamers vanuit de Sonos-app of het venster.

window-pause-everywhere-tip = Zet elke kamer die speelt op pauze. Kamers die de tv afspelen, blijven met rust.
window-resume-everywhere-tip = Start de kamers weer die "overal pauzeren" op pauze zette. Een kamer die je sindsdien startte of veranderde, blijft met rust.

everywhere-some-failed-resume = Niet elke kamer is weer gestart. Controleer de kamers die hierboven staan en voer het opnieuw uit.

cli-all-and-room = --all betekent elke kamer, dus het kan niet met --room. Laat een van de twee weg.

## Why a speaker that plays Atmos is not getting it (src/app/atmos.rs)
## Each line is one sentence. The causes are things to check, in the order people usually find them.

atmos-why-stereo = De tv stuurt gewone stereo, dus de speaker kan geen Atmos afspelen.
atmos-why-multi-pcm = De tv stuurt surround als PCM, en daar zit geen Atmos in.
atmos-why-dolby = De tv stuurt Dolby-geluid zonder Atmos.
atmos-why-dts = De tv stuurt DTS, een ander formaat dan Atmos.
atmos-fix-stereo-tv = Zet in de geluidsinstellingen van de tv de digitale of HDMI-uitgang op Dolby, Auto of Pass-through. PCM of Stereo betekent gewone stereo.
atmos-fix-multi-pcm-tv = Zet in de geluidsinstellingen van de tv de digitale of HDMI-uitgang op Dolby, Auto of Pass-through, zodat de tv het geluid ongewijzigd doorgeeft.
atmos-fix-dolby-tv = Zet in de geluidsinstellingen van de tv de digitale of HDMI-uitgang op Auto of Pass-through. Sommige tv's maken van Atmos gewoon Dolby Digital.
atmos-fix-dts-tv = Kies in de tv-app of op de speler een Dolby- of Atmos-audiospoor als dat er is. Atmos is het formaat van Dolby en DTS bevat het nooit.
atmos-fix-cable = Sluit de speaker aan op de HDMI-poort van de tv die eARC (of ARC) heet, met een kabel die ervoor gemaakt is. Atmos uit de eigen apps van de tv heeft eARC of ARC nodig, geen optisch.
atmos-fix-app = Zoek in de app waarin je kijkt naar een audio-instelling en kies Dolby Atmos, of surround, in plaats van stereo.
atmos-fix-content = Niet alles heeft Atmos. Probeer een film of serie waar Dolby Atmos bij staat.
atmos-why-no-atmos = Deze speaker speelt geen Atmos af, dus er valt niets uit te leggen.
atmos-why-no-tv-input = Deze speaker heeft geen tv-ingang, dus er valt niets uit te leggen.
atmos-why-best = De tv stuurt al Atmos, het beste wat deze speaker afspeelt.
atmos-why-quiet = De tv stuurt nu geen geluid. Speel iets af op de tv en probeer het opnieuw.
atmos-why-cant-tell = We kunnen niet zeggen of deze speaker Atmos afspeelt. Controleer de modelnaam van de speaker in de Sonos-app. Arc, Arc SL, Arc Ultra, Beam (Gen 2) en Era 300 spelen Atmos af.
atmos-why-not-tv = De speaker speelt nu niet de tv af, dus er valt niets uit te leggen. Zet hem op de tv en probeer het opnieuw.
atmos-why-unknown-format = De tv stuurt een formaat dat we niet kennen, dus we kunnen niet zeggen waarom er geen Atmos is.

# Announcing something and putting the music back (src/app/announce.rs, src/adapters/voice.rs).
# { $room } is a room name. Said when an announcement ended before it finished.
recover-ended-announce = De aankondiging in { $room } is de vorige keer niet afgemaakt (sonostune werd afgesloten of de computer viel uit).

# { $room } is a room name and { $level } a number from 0 to 100. Made for the list of what was put back.
recover-item-announce-volume = volume in { $room } { $level }

# Said in the list of what was left alone because it changed since: the music of a room.
recover-item-announce-source = wat er speelde

# { $what } is the kind of music that played, for example "Radio". A note never keeps the speaker's own description of the music, so it can't start it again.
recover-announce-start-by-hand = { $what } speelde voor de aankondiging. sonostune bewaart niet wat er speelde, omdat dat accountgegevens kan bevatten, dus het kan het niet opnieuw starten. Alleen de tv, de line-in en de wachtrij worden weer gekozen, en ze kunnen gestopt blijven. Start het opnieuw in de Sonos-app. Is het muziek uit een app zoals Spotify en start het niet, kies dan in die app opnieuw de speaker.

# { $what } is the kind of music that played, for example "Radio". A note never keeps the speaker's own description of the music, so it can't start it again. { $now } is the plain name of where the speaker is now, for example "TV" or "queue". { $kind } is a key the program picks (tv, line-in, queue, radio or any other): keep the keys.
recover-measure-start-by-hand = { $what } speelde voor de meting. sonostune bewaart niet wat er speelde, omdat dat accountgegevens kan bevatten, dus het kan het niet opnieuw starten. Alleen de tv, de line-in en de wachtrij worden weer gekozen, en ze kunnen gestopt blijven. { $kind ->
    [tv] Nu is de tv gekozen.
    [line-in] Nu is de line-in gekozen.
    [queue] Nu is de wachtrij gekozen.
    [radio] Nu is de radio gekozen.
   *[other] Nu is { $now } gekozen.
  } Start het opnieuw in de Sonos-app. Is het muziek uit een app zoals Spotify en start het niet, kies dan in die app opnieuw de speaker.

# Said after a measurement was cut short, when nothing of ours is left to put back and the speaker is not playing: the music may have been stopped for the quiet part of the measurement. It follows the sentence that says the measurement ended early, so it does not say that again.
recover-measure-stopped = Als er muziek speelde, is die gestopt voor het stille deel van de meting. Start de muziek zelf weer, in de Sonos-app of in de app waar die vandaan kwam, zoals Spotify. Speelt het dan nog niet, kies in die app opnieuw de speaker.

# Said after a measurement was cut short during the noise, when the speaker is on its source again but it is not started. { $kind } is a key the program picks (queue, line-in, radio, or any other): keep the keys.
recover-measure-source-stopped = { $kind ->
    [queue] De wachtrij is weer gekozen, maar niet gestart. Als hij speelde, start hem dan zelf opnieuw, in de Sonos-app.
    [line-in] De line-in is weer gekozen, maar niet gestart. Als hij speelde, start hem dan zelf opnieuw, in de Sonos-app.
    [radio] De radio is weer gekozen, maar niet gestart. Als hij speelde, start hem dan zelf opnieuw, in de Sonos-app.
   *[other] Wat eerder speelde is weer gekozen, maar niet gestart. Als het speelde, start het dan zelf opnieuw, in de Sonos-app.
  }

# { $room } is a room name and { $volume } a number. Part of what a note says the speaker had.
note-held-announce-volume = het volume in { $room } was { $volume }

note-held-announce = er speelde een aankondiging

# { $room } is a room name. { $now } and { $was } are volumes.
note-theirs-announce-volume = het volume in { $room } is { $now } (het was { $was })

note-bad-announce-volume = een volume in de notitie ligt niet tussen 0 en 100, dus het wordt niet gebruikt

note-bad-announce-source = de notitie bevat een bron die we niet zouden hebben bewaard, dus hij wordt niet gebruikt

speaker-cant-pick-track = deze speaker kan niet naar een nummer van zijn wachtrij gaan

# { $room } is a room name.
announce-cant-tell-group = Kon niet zeggen welke kamers samen spelen met { $room }, dus die is overgeslagen. Probeer het zo meteen opnieuw.

# { $room } is a room name.
announce-busy = Een andere sonostune is bezig met { $room } en heeft geen ruimte gemaakt voor de aankondiging. Wacht tot die klaar is en probeer het opnieuw.

# { $room } is a room name. Said when something in this very sonostune has the room and does not make room (a measurement, or a profile held for a while).
announce-busy-here = { $room } is bezig met een meting of een profiel dat een tijdje wordt vastgehouden in deze sonostune. Wacht tot dat klaar is en probeer het opnieuw.

# { $room } is a room name and { $why } the reason from the computer.
announce-cant-lock = Kon { $room } niet klaarmaken ({ $why }). Probeer het opnieuw en controleer of in de instellingenmap geschreven kan worden.

# { $said } is a message about the speaker not being back.
announce-pending = { $said } Los dat eerst op en kondig dan opnieuw aan.

# { $room } is a room name.
announce-cant-read = Kon niet lezen wat { $room } afspeelt, dus er is niets aangekondigd. Controleer of de speaker aanstaat en op dit netwerk zit en probeer het opnieuw.

# { $why } is the reason from the computer.
announce-cant-serve = Kon het geluid niet vanaf deze computer delen ({ $why }). Controleer je firewall en je netwerk en probeer het opnieuw.

# { $room } is a room name and { $why } the reason the speaker gave.
announce-refused = { $room } wilde de aankondiging niet afspelen ({ $why }). Kijk in de Sonos-app en probeer het opnieuw.

# { $room } is a room name and { $firewall } says what to check on this computer.
announce-silent = { $room } heeft de aankondiging nooit opgevraagd. { $firewall }

# { $room } is a room name and { $seconds } a number of seconds.
announce-too-long = De aankondiging in { $room } duurde langer dan { $seconds } seconden, dus we hebben hem gestopt.

# { $room } is a room name.
announce-internal = Er ging iets mis binnen sonostune tijdens het aankondigen in { $room }. We hebben de speaker zo goed mogelijk teruggezet. Controleer hem in de Sonos-app.

# { $room } is a room name and { $level } the volume the announcement plays at.
announce-capped = { $room } heeft een volumegrens, dus de aankondiging speelde op { $level }.

# { $room } is a room name and { $why } the reason from the computer.
announce-ceiling-unread = De volumegrens van { $room } kon niet worden gelezen ({ $why }), dus er is niets afgespeeld. Controleer de instellingenmap en probeer het opnieuw.

# { $room } is a room name.
announce-volume-unread = Kon het volume van { $room } niet lezen, dus er is niets afgespeeld. We kunnen niet beloven dat het niet harder is dan je vroeg. Controleer de kamer in de Sonos-app en probeer het opnieuw.

# { $room } is a room name.
fade-volume-fixed = Het volume van { $room } staat vast, dus een fade kan het niet veranderen. Er is niets veranderd. Open in de Sonos-app de instellingen van { $room }, zet het volume op variabel en probeer het opnieuw.
# { $room } is a room name.
ceiling-volume-fixed = Het volume van { $room } staat vast, dus een grens kan het niet laag houden. Er is niets veranderd. Open in de Sonos-app de instellingen van { $room }, zet het volume op variabel en probeer het opnieuw.
# { $room } is a room name. { $flag } is a command line flag: keep it exactly as it is.
announce-volume-fixed = Het volume van { $room } staat vast, dus de aankondiging kan niet op het volume worden afgespeeld dat je vroeg. Er is niets afgespeeld. Open in de Sonos-app de instellingen van { $room } en zet het volume op variabel, of laat { $flag } weg, en probeer het opnieuw.
# Said in the window instead of the volume slider, when the volume of the room is fixed.
window-volume-fixed = Het volume van deze kamer staat vast, dus er is geen schuif. Wil je dat veranderen, open dan de Sonos-app en kijk in de instellingen van deze kamer.

# Said when a change of the volume is asked for and the volume of the room is fixed.
volume-fixed = Het volume van deze kamer staat vast, dus het kan niet worden veranderd. Open in de Sonos-app de instellingen van deze kamer, zet het volume op variabel en probeer het opnieuw.
# Said in the window instead of the sliders of a group when the volume of every room in it is fixed.
window-volume-fixed-group = Het volume van elke kamer in deze groep staat vast, dus er zijn geen schuiven. Wil je dat veranderen, open dan de Sonos-app en kijk in de instellingen van de kamers.
# Said in the window next to a room of a group whose volume is fixed, in place of its slider.
window-volume-room-fixed = volume staat vast

# { $why } is the reason from the computer.
announce-note-stays = Alles is terug, maar de notitie over de aankondiging kon niet worden verwijderd ({ $why }). Dat is onschuldig: het volgende commando ruimt hem op.

# { $rooms } is a list of room names.
announce-heard = Aangekondigd in { $rooms }.

announce-back = Alles staat weer zoals het was.

# { $room } is a room name, { $got } the volume it has and { $want } the volume it had.
announce-not-back-volume = Het volume in { $room } is { $got }, niet { $want }. Zet het terug in de Sonos-app.

# { $room } is a room name.
announce-cant-check-volume = Kon het volume van { $room } niet controleren. Bekijk het in de Sonos-app.

# { $room } is a room name.
announce-changed = Iemand startte iets anders in { $room } terwijl de aankondiging speelde, dus we hebben het met rust gelaten.

# { $room } is a room name, { $label } what it played and { $why } the reason from the speaker.
announce-not-back-source = { $room } is niet teruggegaan naar { $label } ({ $why }). Start het opnieuw in de Sonos-app. Is het muziek uit een app zoals Spotify en start het niet, kies dan in die app opnieuw de speaker.

# { $room } is a room name.
announce-still-ours = { $room } houdt de aankondiging nog vast. Druk op stop en start dan je muziek in de Sonos-app.

# { $room } is a room name.
announce-cant-check-source = Kon niet controleren wat { $room } nu afspeelt. Bekijk het in de Sonos-app.

cli-announce-stopping = Stoppen en alles terugzetten. Een moment.

# { $command } is a command to type. Keep it exactly as it is.
cli-announce-quitting = Meteen stoppen. Staat de speaker niet zoals hij was, voer dan uit: { $command }

cli-move-stopping = Stoppen. Is de muziek al onderweg, dan wordt de verplaatsing eerst afgemaakt. Een moment.

# Ctrl-C is a key combination: keep it.
cli-move-waiting = De kamers worden nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.

cli-move-quitting = Meteen stoppen. De verplaatsing kan half af zijn, dus controleer beide kamers in de Sonos-app.

# { $why } is the reason from the computer.
cli-move-no-ctrlc = Kon Ctrl-C niet instellen, dus de verplaatsing kon niet beloven de kamers terug te zetten en is niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.

cli-announce-stopped = Eerder gestopt. Alles is teruggezet.

# { $command } is a command to install a voice and { $play } a command to play a recording. Keep both exactly as they are.
voice-missing-linux = Er is geen spraakprogramma gevonden. Installeer er een, bijvoorbeeld: { $command }. Of neem het bericht op als audiobestand en speel dat af met: { $play }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-windows = Windows startte zijn stem niet. Controleer of PowerShell werkt en of er een stem is geïnstalleerd onder Instellingen, Tijd en taal, Spraak. Of neem het bericht op als audiobestand en speel dat af met: { $command }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-mac = Het say-commando van de Mac startte niet. Neem het bericht op als audiobestand en speel dat af met: { $command }

# { $command } is a command to type. Keep it exactly as it is.
voice-missing-other = Deze computer heeft geen stem die we kunnen gebruiken. Neem het bericht op als audiobestand en speel dat af met: { $command }

# { $why } is the reason from the computer.
voice-no-folder = Kon geen plek maken voor het gesproken bericht ({ $why }). Controleer of deze computer vrije ruimte heeft en probeer het opnieuw.

# { $max } is a number of characters.
announce-message-too-long = Dat bericht is te lang om uit te spreken. Houd het onder { $max } tekens, of neem het op als audiobestand en gebruik: sonostune announce message.mp3

announce-some-failed = Niet alles ging zoals gepland. Lees de regels hierboven en probeer het opnieuw.

# { $var } is the name of an environment variable. Keep it exactly as it is.
net-guard = Het netwerk is uitgezet omdat { $var } is ingesteld, dus er is niets naar een speaker gestuurd. Haal het weg om sonostune normaal te gebruiken.

## Volume ceiling (src/app/ceiling.rs)

# { $raw } is what the person typed.
ceiling-bad = '{ $raw }' is geen volumegrens. Typ een getal van 1 tot 100, of off om de grens weg te halen.
# { $room } is a room name. { $level } is the ceiling. { $command } is a command to type: keep it exactly as it is.
# { $service } is a command to type: keep it exactly as it is.
ceiling-set = Het volume in { $room } blijft niet boven { $level } staan. Dit werkt alleen zolang sonostune draait: laat het venster open, voer { $command } uit en laat dat draaien, of installeer de achtergronddienst met { $service }.
# { $volume } is the volume now. { $level } is the ceiling.
ceiling-set-above = Het staat nu op { $volume } en gaat naar { $level } zodra sonostune meekijkt.
# { $room } is a room name.
ceiling-off = De grens voor { $room } staat uit. De speaker blijft zoals hij is.
ceiling-none-here = { $room } had geen grens, dus er is niets veranderd.
# { $room } is a room name. { $max } is how many rooms at most. { $list_command } and { $command } are commands to type: keep them exactly as they are.
ceiling-too-many = Er is geen grens ingesteld voor { $room }: { $max } kamers hebben er al een, en meer houdt sonostune niet bij. Typ { $list_command } om te zien welke kamers er een hebben. Haal er in een van die kamers een weg (typ daar { $command }) en probeer het dan opnieuw.
# { $command } is a command to type: keep it exactly as it is.
ceiling-none-set = Geen enkele kamer heeft een grens. Typ { $command } om er een in te stellen.
# One room in the list of ceilings: { $room } is a room name, { $level } is its ceiling.
ceiling-item = { $room } op { $level }
# { $list } is the rooms with their ceilings. { $command } is a command to type: keep it exactly as it is.
# { $service } is a command to type: keep it exactly as it is.
ceiling-list = Grenzen: { $list }. Ze werken alleen zolang sonostune draait: laat het venster open, voer { $command } uit en laat dat draaien, of installeer de achtergronddienst met { $service }.
# { $room } is a room name.
ceiling-room-missing = Kan { $room } niet vinden op het netwerk, dus de grens ervan wordt voorlopig niet bewaakt. Controleer of de speaker aanstaat.
ceiling-cant-see-rooms = Kan de andere kamers niet zien, dus hun grenzen worden voorlopig niet bewaakt. Controleer of de speakers aanstaan en op hetzelfde netwerk zitten.
# { $room } is a room name. { $why } is the reason from the speaker.
ceiling-cant-check = Kon de grens voor { $room } niet bewaken ({ $why }). Het wordt zo meteen opnieuw geprobeerd.
# { $room } is a room name. { $level } is its ceiling.
ceiling-not-taken = { $room } kwam niet omlaag naar { $level }. Het wordt zo meteen opnieuw geprobeerd. Blijft het gebeuren, controleer dan de volumegrens in de Sonos-app.
# { $room } is a room name. { $from } is how loud it was, { $to } is what it was turned down to.
ceiling-pulled = { $room } is van { $from } naar { $to } gezet, zijn grens.
# { $word } is the word that starts the part of a rule, keep it exactly as it is.
rule-ceiling-value = Achter { $word } moet een volume van 1 tot 100 staan, bijvoorbeeld { $word } 30.
# { $level } is the highest volume the rule allows.
rule-action-ceiling = houd het volume op { $level } of lager
# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-ceilings-cant-read = kan { $file } niet lezen ({ $why }). De volumegrenzen worden niet bewaakt totdat het bestand gelezen kan worden. Verwijder dat bestand en stel de grenzen opnieuw in.
# { $room } is a room name. { $ceiling } is its ceiling. { $volume } is the volume a measurement needs. { $command } is a command to type: keep it exactly as it is.
measure-over-ceiling = De grens voor { $room } is { $ceiling } en een meting heeft { $volume } nodig. Er is niets afgespeeld. Wil je toch meten, voer dan { $command } uit, meet, en stel de grens daarna opnieuw in.

# Shown when "sonostune ceiling watch" starts, after the list of ceilings.
cli-ceiling-intro = Elke keer dat een kamer zachter wordt gezet, staat dat hier. Ctrl-C stopt het. Stoppen verandert niets op de speaker.
# Shown when "sonostune ceiling watch" is run before any ceiling is set. { $command } is a command to type: keep it exactly as it is.
cli-ceiling-none-run = Nog geen enkele kamer heeft een grens, dus er is niets om te bewaken. Stel eerst een grens in, bijvoorbeeld { $command }.
# Shown when Ctrl-C is pressed during "sonostune ceiling watch".
cli-ceiling-stopping = stoppen

# Window: the switch for a room's volume ceiling, and its hover help.
window-ceiling = volumegrens
window-ceiling-tip = Het volume in deze kamer wordt zachter gezet als het boven dit niveau komt, wie het ook hoger zette. Het werkt zolang dit venster open is, ook als de automatische profielen aan of uit staan, en zolang sonostune op een computer draait of als achtergronddienst. Als sonostune dicht is en er geen dienst draait, houdt niets de grens vast. Uit betekent geen grens, en uitzetten verandert niets op de speaker.

# Said on the phone, which has no background service.
window-ceiling-tip-phone = Het volume in deze kamer wordt zachter gezet als het boven dit niveau komt, wie het ook hoger zette. Het werkt zolang sonostune open is. Als sonostune dicht is, houdt niets de grens vast. Uit betekent geen grens, en uitzetten verandert niets op de speaker.
## Back up the whole system and put it back (src/app/backup.rs)
## { $command } is a command to type. Keep it exactly as it is.

backup-not-ours = Dat bestand is geen sonostune-back-up. Kies het bestand dat { $command } maakte, of maak er een nieuwe back-up mee.
backup-newer = Die back-up is gemaakt door een nieuwere sonostune. Werk sonostune bij en probeer het opnieuw.
backup-too-big = Dat bestand is te groot voor een sonostune-back-up. Kies het juiste bestand, of maak een nieuwe back-up.
backup-damaged-line = Dat back-upbestand is beschadigd rond regel { $line }. Gebruik een andere kopie ervan, of maak een nieuwe back-up.
backup-cut-short = Dat back-upbestand is afgekapt. Gebruik een andere kopie ervan, of maak een nieuwe back-up.
backup-file-exists = Er is al een bestand dat { $file } heet. Kies een andere naam, of verwijder dat bestand eerst.
# { $why } is the reason from the computer, for example "disk full".
backup-cant-write = Kon { $file } niet schrijven ({ $why }). Controleer of de map bestaat en of je erin kunt schrijven en probeer het opnieuw.
# { $why } is the reason from the computer, for example "no such file".
backup-cant-read = Kon { $file } niet lezen ({ $why }). Controleer de naam en probeer het opnieuw.
backup-no-rooms = Geen enkele kamer kon worden gelezen, dus er valt niets te back-uppen. Controleer of de speakers aanstaan en op dit netwerk zitten en probeer het opnieuw.
backup-room-unread = { $room } kon niet worden gelezen, dus hij zit niet in de back-up. Controleer of hij aanstaat en maak de back-up opnieuw.
# { $room } is a room name. Said when a backup is made and the room's list of who plays what could not be read, so the backup does not have it for this room.
backup-layout-unread = { $room }: welke speaker welke taak heeft kon net niet worden gelezen, dus de back-up heeft dat niet voor deze kamer. Kijk of de speakers van de kamer aan staan en maak de back-up dan opnieuw als je wilt dat de controle deze kamer vergelijkt.
backup-groups-unread = De groepen konden niet worden gelezen, dus ze zitten niet in de back-up. Terugzetten laat groepen zoals ze zijn.
backup-profile-unread = Het profiel '{ $name }' kon niet worden gelezen, dus het zit niet in de back-up.
backup-alarms-odd = Wekkers die niet gelezen konden worden, of die een schema hebben dat sonostune niet kent, zijn weggelaten uit de back-up: { $count }.
backup-alarms-unread = De wekkers konden niet worden gelezen, dus ze zitten niet in de back-up.
backup-pins-unread = De vastgezette kamers konden niet worden gelezen, dus ze zitten niet in de back-up.
backup-rules-unread = De automatische regels konden niet worden gelezen, dus ze zitten niet in de back-up.
# { $max } is a number, the most rules a backup can hold.
backup-rules-too-many = Er zijn meer dan { $max } automatische regels en zoveel passen er niet in een back-up, dus ze zitten er niet in. Haal regels weg die je niet nodig hebt en maak de back-up opnieuw.
# { $command } is a command to type. Keep it exactly as it is.
backup-saved = { $file } is bewaard: { $rooms ->
    [one] { $rooms } kamer
   *[other] { $rooms } kamers
  }, { $profiles ->
    [one] { $profiles } profiel
   *[other] { $profiles } profielen
  } en { $alarms ->
    [one] { $alarms } wekker
   *[other] { $alarms } wekkers
  }. Zet hem terug met: { $command }
backup-some-missing = De back-up is bewaard, maar niet alles kon worden gelezen (zie hierboven). Los dat op en maak een nieuwe back-up.

# One setting of one room. { $from } and { $to } are the old and the new value.
backup-line-set = { $room }: { $name } van { $from } naar { $to }
# A setting of one room that is off now and stays off, but the backup kept another level for it (speech enhancement keeps
# one while it is off). { $name } is the setting.
backup-line-speech-level = { $room }: { $name } blijft uit en krijgt het niveau terug dat de back-up bewaarde
# { $summary } is one alarm in words: its time, days, volume and room.
backup-line-alarm = De wekker toevoegen: { $summary }
# { $summary } is one alarm in words. { $plays } is what it played, for example a playlist name.
backup-line-alarm-chime = De wekker toevoegen: { $summary }. Hij speelde { $plays }, en dat bewaart een back-up niet, dus hij speelt de Sonos-beltoon. Stel zijn muziek opnieuw in in de Sonos-app.
backup-line-profile-add = Het profiel '{ $name }' toevoegen
backup-line-profile-replace = Het profiel '{ $name }' vervangen door het bewaarde
# { $name } is one of the four built-in profiles.
backup-line-own-add = '{ $name }' het eigen geluid uit de back-up geven
backup-line-own-replace = Je eigen geluid voor '{ $name }' vervangen door dat uit de back-up
# { $rooms } is a list of room names.
backup-line-pins = Vastgezette kamers worden: { $rooms }
backup-none = geen
# The rules themselves are listed under this line.
backup-line-rules = Automatische regels: { $count } terugzetten (je hebt er nu { $old })
# Said when the backup had automatic profiles on and they are off now. A restore never changes that switch.
backup-rules-were-on = In de back-up stonden de automatische profielen aan. De schakelaar blijft zoals hij nu staat. Zet ze zelf aan als je ze wilt.
# { $room } is a room name. Said in the preview and after a restore when the speakers of a room do not do the same jobs as in the backup. The differences follow, one line each.
backup-layout-differs = In { $room } zijn de speakers niet ingesteld zoals in de back-up. Een herstel verandert nooit hoe speakers zijn ingesteld, dus dit blijft zoals het is.
backup-nothing-else-to-change = Er wordt verder niets teruggezet.
backup-line-join = { $room } sluit aan bij { $lead }
backup-line-leave = { $room } verlaat zijn groep en speelt alleen
# { $settings } is a list of setting names.
backup-left-out = { $room }: weggelaten, omdat deze kamer ze niet heeft: { $settings }.
backup-skip-gone = { $room }: nu niet op het netwerk, dus daar wordt niets teruggezet. Zet hem aan en voer restore opnieuw uit.
backup-skip-replaced = { $room }: er is een kamer met deze naam, maar het is een andere speaker, dus daar wordt niets teruggezet.
# { $was } and { $now } are model names.
backup-skip-model = { $room }: de back-up is van een { $was }, maar het is nu een { $now }, dus daar wordt niets teruggezet.
backup-skip-unreadable = { $room }: kon niet worden gelezen, dus daar wordt niets teruggezet. Controleer of hij aanstaat en voer restore opnieuw uit.
backup-alarms-present = Wekkers die er al zijn, blijven met rust: { $count }.
backup-alarm-unplaced = De wekker van { $time } in { $room } wordt niet teruggezet, omdat die kamer dat ook niet wordt.
backup-nothing-to-change = Alles is al zoals in de back-up. Er valt niets te veranderen.
backup-no-tuning = Trueplay-afstemming hoort niet bij een back-up, omdat die niet teruggeschreven kan worden. Heeft een kamer het nodig, voer Trueplay dan opnieuw uit in de Sonos-app.
backup-plays-unknown = andere muziek
backup-alarms-unchecked = De wekkers konden niet worden gecontroleerd, dus er worden er geen teruggezet. Probeer het zo meteen opnieuw.
backup-profile-unchecked = Het profiel '{ $name }' kon niet worden gecontroleerd, dus het blijft met rust.
# { $name } is the name of a profile in the backup. Windows keeps names like nul, con, aux, prn, com1 and lpt1 for its own use.
backup-profile-windows = Het profiel '{ $name }' blijft weg. Windows houdt die naam voor zichzelf, dus deze computer kan er geen profiel mee maken. De rest van de back-up wordt wel teruggezet.
backup-pins-unchecked = De vastgezette kamers konden niet worden gecontroleerd, dus ze blijven met rust.
backup-rules-unchecked = De automatische regels konden niet worden gecontroleerd, dus ze blijven met rust.
# { $name } is the name of a scene.
backup-scene-unread = De scene '{ $name }' past niet helemaal in de back-up, dus hij zit er niet in. Zijn naam, een kamer of de titel van de muziek is te lang of heeft een teken dat niet kan worden bewaard.
# { $why } says what is wrong with the list of scenes and what to do.
backup-scenes-unread = De scenes konden niet worden gelezen, dus ze zitten niet in de back-up. { $why }
# { $why } says what is wrong with the list of scenes and what to do.
backup-scenes-unchecked = De scenes die je nu hebt konden niet worden gecontroleerd, dus ze blijven met rust. { $why }
# { $max } is a number, the most scenes there can be.
backup-scenes-full = Met de scenes uit de back-up zou je meer dan { $max } scenes hebben. Ze blijven met rust. Haal scenes weg die je niet nodig hebt en zet de back-up dan opnieuw terug.
# { $kb } is a number, the most kilobytes the list of scenes can take.
backup-scenes-big = Met de scenes uit de back-up zou de lijst met scenes groter zijn dan { $kb } KB, en zo groot kan hij niet worden. Ze blijven met rust. Haal scenes weg die je niet nodig hebt en zet de back-up dan opnieuw terug.
# { $name } is the name of a scene.
backup-scene-changed-since = De scene '{ $name }' is bewaard of veranderd nadat je de wijzigingen had bekeken, dus hij is niet vervangen. Zet de back-up opnieuw terug om de nieuwe lijst te zien.
# { $name } is the name of a scene.
backup-scene-gone-since = De scene '{ $name }' is verwijderd nadat je de wijzigingen had bekeken, dus hij is niet teruggezet. Zet de back-up opnieuw terug om de nieuwe lijst te zien.
# { $added } and { $changed } are numbers of scenes. The names are listed under this line.
backup-line-scenes = Scenes: { $added } erbij, { $changed } vervangen
# { $scene } is what a scene from the backup does: its name, its rooms with their volumes, and its sound profile and favourite. There is no scene with this name here now.
backup-detail-scene-added = Nieuw: { $scene }
# { $scene } is what the scene you have now does, with its name. The one from the backup replaces it.
backup-detail-scene-now = Je hebt nu: { $scene }
# { $scene } is what the scene from the backup does, with its name. It replaces the one you have now.
backup-detail-scene-changed = Vervangen door die uit de back-up: { $scene }
# { $names } is a list of scene names. A restore never removes a scene.
backup-detail-scenes-stay = Blijven zoals ze zijn: { $names }
backup-groups-unchecked = { $room }: zijn groep kon niet worden gecontroleerd, dus die blijft met rust.
backup-group-lead-missing = { $room }: de kamer waarmee hij speelde wordt niet teruggezet, dus zijn groep blijft met rust.
backup-group-lead-moves = { $room }: zijn groep blijft voorlopig met rust, omdat { $lead } eerst bij een andere kamer moet aansluiten. Voer daarna restore opnieuw uit.

backup-restored = Klaar. Geschreven wijzigingen: { $count }.
backup-room-changed = De kamers zijn niet degene waarvoor het voorbeeld is gemaakt. Voer restore opnieuw uit om te zien wat het nu zou doen.
# { $step } is one step in words. { $why } is what the speaker or the computer said.
backup-step-failed = { $step } mislukte ({ $why })
# { $step } is the step that failed, with the reason.
backup-failed = Halverwege gestopt: { $step }.
# { $step } is why the restore stopped. Shown instead of backup-failed when nothing was written at all.
backup-failed-untouched = Gestopt voordat er iets was veranderd: { $step }.
# { $steps } is a list of steps.
backup-failed-put-back = Geschreven en daarna teruggezet zoals het was: { $steps }.
# { $steps } is a list of steps.
backup-failed-stuck = Geschreven en niet teruggezet, dus controleer deze zelf: { $steps }.
# { $step } is the step that added the alarm, in words. { $list } and { $remove } are commands to type. Keep them exactly as they are.
backup-alarm-no-number = De wekker is toegevoegd en sonostune kan hem niet zelf weghalen, omdat de speaker het nummer niet doorgaf ({ $step }). Haal hem weg in de Sonos-app, of zoek het nummer op met { $list } en voer { $remove } uit.
# { $steps } is a list of steps.
backup-failed-not-done = Niet geprobeerd: { $steps }.
# { $command } is a command to type. Keep it exactly as it is.
backup-failed-next = Los het probleem op en voer { $command } opnieuw uit. Wat al goed is, blijft met rust.
backup-and-more = en nog { $count }
backup-room-measuring = { $room } wordt gemeten, dus wat hij nu aangeeft kan tijdelijk zijn. Maak de back-up opnieuw als de meting klaar is.
# { $room } is a room name. Said when a backup is made while a fade of the volume runs in that room.
backup-room-fading = Het volume van { $room } verandert langzaam, dus wat hij nu aangeeft is tijdelijk. Maak de back-up opnieuw als de fade klaar is.

# { $room } is a room name.
backup-room-announcing = { $room } speelt een aankondiging af, dus zijn volume en bron kunnen tijdelijk zijn. Maak de back-up opnieuw als de aankondiging klaar is.
# A heading over the automatic rules you have now, which a restore replaces. The rule lines follow it.
backup-detail-rules-now = Je regels nu, die worden vervangen:
# A heading over the automatic rules in the backup. The rule lines follow it.
backup-detail-rules-from = Regels uit de back-up:
# { $sets } is a list of settings with their values, from the profile you have now.
backup-detail-sets-now = Nu heeft het: { $sets }.
# { $sets } is a list of settings with their values, from the backup.
backup-detail-sets = Uit de back-up: { $sets }.
# A profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. A profile no longer uses those.
backup-detail-sets-now-unused = Nu heeft het: niets wat nog gebruikt wordt.
backup-detail-sets-unused = Er zit niets in wat nog gebruikt wordt (een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in).
backup-join-may-skip = Een kamer wordt niet aangesloten bij een kamer die speelt als je ja zegt, omdat aansluiten daar geluid zou starten. Daarna wordt hij genoemd, met wat je typt om hem zelf aan te sluiten.
# { $command } is a command to type. Keep it exactly as it is.
backup-nothing-restorable = Geen enkele kamer in deze back-up is bruikbaar, dus er is niets teruggezet, ook de profielen en regels niet. Zet de speakers aan en controleer of ze op dit netwerk zitten (voer { $command } uit om ze te zien) en voer restore dan opnieuw uit.
backup-stopped = Je hebt het terugzetten gestopt.
# Said when a measurement started while a restore was running. The speakers belong to the measurement then.
backup-blocked = Er begon een meting, dus het terugzetten stopte.
# Said when the person left the app (the phone) while a restore ran. Like backup-blocked, for another reason.
backup-left = Je hebt de app verlaten, dus het terugzetten is gestopt.
# { $room } is a room that automatic profiles changed and have not put back yet.
backup-rules-running = Automatische profielen hebben het geluid van { $room } veranderd en nog niet teruggezet. Zet de automatische profielen uit, wacht tot het geluid terug is en zet dan de back-up terug.
# { $room } is a room that something else is changing right now, for example a measurement or a fade.
backup-room-busy = { $room } is nu bezig: een meting, een fade, een aankondiging of automatische profielen gebruiken hem. Er is dus niets teruggezet. Wacht tot dat klaar is, of zet de automatische profielen uit, en zet de back-up dan terug.
# { $room } is a room. { $why } is the reason from the computer, for example "disk full".
backup-room-cant-lock = We konden { $room } niet klaarmaken voor het terugzetten ({ $why }), dus er is niets teruggezet. Controleer of de instellingenmap gebruikt kan worden en probeer het opnieuw.
# { $room } is a room that something changed and did not put back. { $command } is a command to type. Keep it exactly as it is.
backup-note-pending = Iets wat halverwege stopte, heeft { $room } veranderd achtergelaten. Zet de kamer eerst terug en zet dan de back-up terug. Om de kamer terug te zetten, typ je: { $command }
# { $command } is a command to type. Keep it exactly as it is.
backup-join-skipped = { $room } is niet aangesloten bij { $lead }, omdat de groep van { $lead } speelt, of omdat de speakers niet konden zeggen of dat zo is. Sluit hem zelf aan met: { $command }

cli-restore-ask = Deze terugzetten? Typ yes om door te gaan:
cli-restore-cancelled = Er is niets veranderd.
# { $name } is the name of a profile. The person types yes to go ahead: keep the word yes as it is.
cli-remove-ask = Het profiel '{ $name }' verwijderen? Dit kun je niet terugdraaien. Typ yes om door te gaan:
# { $name } is one of the four built-in profiles. The person types yes to go ahead: keep the word yes as it is.
cli-remove-original-ask = Het originele '{ $name }' terugzetten? Je eigen versie is dan weg. Typ yes om door te gaan:
cli-remove-cancelled = Er is niets veranderd.
# { $why } is the reason from the computer.
cli-restore-no-ctrlc = Kon Ctrl-C niet instellen, dus terugzetten kon niet beloven dingen terug te zetten als je stopte en is niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.
cli-restore-stopping = Stoppen. Wat al geschreven is, wordt teruggezet. Druk je nog eens op Ctrl-C terwijl er wordt teruggezet, dan wacht het tot alles terug is, zodat de kamers niet half veranderd blijven.
cli-restore-still-putting-back = Er wordt nog teruggezet. Wacht even: nu weggaan zou de kamers half veranderd achterlaten.
cli-backup-and-room = Een back-up omvat elke kamer, dus --room kan er niet bij. Laat het weg.

window-backup = back-up maken
window-backup-tip = Bewaar de instellingen van elke kamer, je profielen, wekkers, vastgezette kamers, automatische regels en scenes in één bestand, in een map die je kiest
window-put-back = back-up terugzetten
window-put-back-tip = Zet een back-upbestand terug. Je ziet eerst wat er zou veranderen en er verandert niets totdat je ja zegt.
window-backup-title = Kies de map voor de back-up
window-put-back-title = Kies een back-upbestand
# The first lines of the backup page on the computer: what a backup is.
window-backup-computer-intro = Een back-up is één bestand met de instellingen van elke kamer, je profielen, wekkers, vastgezette kamers, automatische regels en scenes. Je kiest zelf de map. Een back-up van een ander apparaat werkt hier ook, en andersom.

# Window: the choice of language, kept in the settings. The names of the languages themselves ("English", "Nederlands") are not messages.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-language-auto = { $device ->
    [computer] taal van deze computer
    [tablet] zoals de tablet
   *[phone] zoals de telefoon
  }
# { $language } is the name of a language written in that language, for example "Nederlands". Said after picking one in the window.
window-language-restart = Bewaard. Sluit sonostune en open het opnieuw om het in het { $language } te lezen.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-language-restart-auto = { $device ->
    [computer] Bewaard. Sluit sonostune en open het opnieuw om de taal van deze computer te gebruiken.
    [tablet] Bewaard. Sluit sonostune en open het opnieuw om de taal van deze tablet te gebruiken.
   *[phone] Opgeslagen. Sluit sonostune en open het opnieuw om de taal van deze telefoon te gebruiken.
  }
# The line on the language page of the computer's window.
window-language-hint = Kies de taal. Die gaat in als sonostune de volgende keer start.
window-restore-title = Dit terugzetten?
window-restore-yes = terugzetten
window-restore-no = annuleren
window-restore-measuring = Er loopt een meting, dus er is niets teruggezet. Wacht tot die klaar is en probeer het opnieuw.
window-restore-closing = Het venster wordt gesloten, dus er is niets teruggezet. Wacht tot het venster dicht is, open het opnieuw en probeer het dan.
window-restore-working = De back-up wordt teruggezet. Even geduld.
window-restore-blocks-measuring = Er loopt een terugzetting, dus de meting is niet gestart. Wacht tot die klaar is en probeer het opnieuw.
# { $off } is the words the automatic profiles section shows when it is off (window-auto-not-switching).
window-restore-rules-on = Er is niets teruggezet. De automatische profielen staan aan, of zijn nog bezig het geluid terug te zetten. Zet ze uit in het onderdeel automatische profielen totdat er "{ $off }" staat, wacht een paar seconden tot het geluid terug is en probeer het opnieuw.

## History of what played (src/domain/history.rs, src/app/history.rs)

# What was played. { $shape } is a key the program picks: keep the keys. { $title }, { $artist } and { $album } come from the music. For radio, { $album } is the station's name.
history-what = { $shape ->
    [by-album] { $title } van { $artist }, van { $album }
    [by] { $title } van { $artist }
    [radio-song] { $title } van { $artist }, op { $album }
    [radio-title] { $title }, op { $album }
    [radio-station] { $title } (radio)
   *[plain] { $title }
  }
# One line of the history. { $time } is a date and a time like 2026-12-08 21:14, { $room } a room name, { $what } what was played.
history-line = { $time } { $room }: { $what }
# { $command } is a command to type.
# { $service } is a command to type: keep it exactly as it is.
history-now-on = De geschiedenis staat aan. sonostune bewaart wat er speelt, met de kamer en de tijd, alleen op deze computer. Het ziet alleen wat er speelt zolang sonostune draait: houd het venster open, voer { $command } uit, of installeer de achtergronddienst met { $service }.
# { $command } is a command to type.
history-now-off = De geschiedenis staat uit. Er wordt niets nieuws bewaard. Wat bewaard was, blijft staan totdat je het leegmaakt met { $command }.
# { $count } is a number.
history-cleared = { $count ->
    [one] De geschiedenis is nu leeg. Eén onderdeel is verwijderd.
   *[other] De geschiedenis is nu leeg. { $count } onderdelen zijn verwijderd.
  }
# Said when the history was not added to because another copy of sonostune was using it. Nothing is lost for good: the next song is kept as usual.
history-busy-adding = Een nummer is niet aan de geschiedenis toegevoegd, omdat een andere kopie van sonostune hem op dat moment gebruikte. Je hoeft niets te doen: sonostune bewaart het volgende nummer gewoon.
# Said when the history was not emptied because another copy of sonostune was using it. Nothing was emptied.
history-busy-emptying = De geschiedenis is niet leeggemaakt, omdat een andere kopie van sonostune hem op dat moment gebruikte. Er is niets verwijderd. Wacht even en probeer het opnieuw.
# { $query } is the words the person looked for.
history-no-match = Niets in de geschiedenis past bij "{ $query }". Probeer minder woorden, of laat de woorden weg om alles te zien.
# { $command } is a command to type.
# { $service } is a command to type: keep it exactly as it is.
history-empty-on = Er is nog niets bewaard. De geschiedenis ziet alleen wat er speelt zolang sonostune draait: houd het venster open, voer { $command } uit, of installeer de achtergronddienst met { $service }.
# { $command } is a command to type.
history-empty-off = De geschiedenis staat uit, dus er is niets bewaard. Zet hem aan met { $command }.
# { $shown } and { $total } are numbers. { $flag } is an option to type.
history-more = De nieuwste { $shown } van { $total } worden getoond. Voeg { $flag } toe met een groter getal om meer te zien, of 0 om alles te zien.
# { $command } is a command to type.
history-export-nothing = Er valt nog niets te exporteren, omdat de geschiedenis leeg is. Zet hem aan met { $command }, laat wat muziek spelen en probeer het opnieuw.
# { $count } is a number. { $file } is a path.
history-exported = { $count ->
    [one] Eén onderdeel bewaard in { $file }. Een spreadsheetprogramma kan het openen.
   *[other] { $count } onderdelen bewaard in { $file }. Een spreadsheetprogramma kan het openen.
  }
# { $file } is a path.
history-export-exists = { $file } bestaat al, dus er is niets bewaard. Kies een andere bestandsnaam, of verplaats dat bestand eerst.
# { $file } is a path. { $why } is the reason from the computer.
history-export-cant = kan { $file } niet bewaren ({ $why }). Kies een map waarin je kunt schrijven en probeer het opnieuw.
# { $file } is a path. { $why } is a short reason, for example "it is too big". { $command } is a command to type.
store-history-cant-read = kan { $file } niet lezen ({ $why }). Voer { $command } uit om de geschiedenis leeg te maken en opnieuw te beginnen, of verwijder dat bestand.
# { $command } is a command to type.
cli-history-record-off = De geschiedenis staat uit, dus er zou niets worden bewaard. Zet hem aan met { $command } en voer dit dan opnieuw uit.
# { $room } is a room name.
cli-history-recording = Wat er speelt in { $room } wordt bewaard. Druk op Ctrl-C om te stoppen.

window-history = geschiedenis
window-history-reading = de geschiedenis wordt gelezen
window-history-on = Bewaar een geschiedenis van wat er speelt
window-history-on-tip = Bewaart de titel, artiest, het album, de kamer en de tijd van elk nummer, alleen op deze computer. Er wordt niets ergens heen gestuurd. Het ziet alleen wat er speelt zolang dit venster open is of de achtergronddienst draait.
window-history-search = zoeken
window-history-search-tip = Typ een paar woorden, zoals een nummer, een artiest of een kamer. Elk woord moet passen.
window-history-empty-off = De geschiedenis staat uit. Zet hem hierboven aan en wat er vanaf dan speelt, wordt hier bewaard.
window-history-empty-on = Er is nog niets bewaard. Wat er speelt zolang dit venster open is of de achtergronddienst draait, wordt hier bewaard.
window-history-no-match = Niets past. Probeer minder woorden.
# { $shown } and { $total } are numbers.
window-history-more = De nieuwste { $shown } van { $total } worden getoond. Gebruik "zoeken" om het te beperken.
window-history-clear = geschiedenis leegmaken
window-history-clear-sure = Definitief leegmaken?
window-history-clear-yes = ja, leegmaken
window-history-clear-no = houden

## The phone's microphone (src/app/phone_mic.rs, #38)

mic-phone-reason = Om de kamer te meten luistert sonostune met de microfoon van je telefoon naar de ruis. Het luistert alleen terwijl een meting loopt en bewaart geen opname.
mic-phone-allow = microfoon toestaan
mic-phone-denied = Je hebt de microfoon niet toegestaan, dus sonostune kan de kamer niet meten. Al het andere werkt nog. Je kunt hem nu alsnog toestaan.
mic-phone-blocked = De microfoon staat uit voor sonostune, dus het kan de kamer niet meten. Al het andere werkt nog. Zo zet je hem aan: open de Instellingen van de telefoon, dan Apps, dan sonostune, dan Rechten, dan Microfoon, en kies "Tijdens gebruik van de app". Kom daarna hier terug.
mic-phone-open-settings = instellingen openen
mic-phone-waiting = Wachten op je antwoord op het scherm van de telefoon.
# { $kind } is a key the program picks: builtin, headset, usb or other. Keep the keys.
mic-phone-kind = { $kind ->
    [builtin] de eigen microfoon van de telefoon
    [headset] de microfoon van je headset
    [usb] een USB-microfoon
   *[other] een microfoon
  }
# { $what } is the kind of microphone and { $product } the name the phone gives it.
mic-phone-named = { $what } ({ $product })

# Shown in the demo window where the favourites and the music servers would be.
window-demo-no-music = Favorieten en muziekservers zitten niet in de demo. Je eigen speaker heeft ze wel.

# Shown in the demo window where the favourites would be, while the switch "Expert settings" is off (the music servers are not there then).
window-demo-no-favourites = Favorieten zitten niet in de demo. Je eigen speaker heeft ze wel.

# Said in the demo when pausing every room is asked for: the demo has one room.
demo-no-everywhere = De demo heeft één kamer, dus er valt niets overal op pauze te zetten. Gebruik de pauzeknop bij het nummer.

# --- what another app shared (the phone's share menu)

# Said when something was shared that is not an audio file or a link.
incoming-nothing = sonostune kan audiobestanden en links naar audio afspelen, zoals een radiostream. Deel er een van en probeer het opnieuw.
# Said when shared text has no web link in it.
incoming-no-link = Er zit geen weblink in wat je deelde. sonostune speelt audiobestanden en links naar audio af, zoals een radiostream. Deel er een van en probeer het opnieuw.
# { $site } is the name of a website, for example open.spotify.com.
incoming-service = Links van { $site } openen een pagina of een app, geen geluid dat sonostune naar de speaker kan sturen. sonostune speelt audiobestanden en directe links naar audio af, zoals een radiostream. Open die muziek in plaats daarvan in de Sonos-app, of deel er een van.
# The name given to a shared audio file that came without a name.
incoming-file-name = gedeelde audio
incoming-file-gone = sonostune kan dat bestand niet meer lezen. Deel het opnieuw vanuit de andere app en probeer het opnieuw.
# Said when reading a shared file failed half way, after the song that was playing from this phone was let go.
incoming-read-failed = sonostune kon het lezen van dat bestand niet afmaken, dus het nummer dat vanaf deze telefoon speelde, kan stoppen. Deel het bestand opnieuw en probeer het opnieuw.
# { $mb } is a whole number of megabytes.
incoming-too-big = Dat bestand is te groot om zo af te spelen. Het meeste wat sonostune aanneemt is { $mb } MB. Deel een kleiner bestand, of speel het af vanuit de Sonos-app.
incoming-title = Afspelen wat je deelde?
# { $what } is the name of a file, or the website of a link. { $room } is the name of a room.
incoming-question = { $what } afspelen in { $room }?
incoming-play = hier afspelen
incoming-other-room = andere kamer kiezen
# { $what } is the name of a file, or the website of a link.
incoming-pick = Je deelde { $what }. Kies de kamer waarin je het wilt afspelen.

incoming-profile-title = Dit profiel bewaren?

# { $name } is the name of a profile. { $room } is the name of a room.
incoming-profile-question = Het profiel { $name } bewaren? Het wordt alleen bewaard. Er verandert niets op { $room }.

incoming-profile-save = bewaar het

# { $name } is the name of a profile.
incoming-profile-pick = Je hebt het profiel { $name } gescand. Open een kamer om het te bewaren. Er verandert niets op de speaker.

incoming-profile-name = een gedeeld profiel

## Fading the volume (src/domain/fade.rs, src/app/fade.rs)

# How long a fade takes. 10m, 1h, 1h30m and 90 are what to type: keep them. { $text } is what was typed.
fade-unreadable = Kon "{ $text }" niet lezen als tijdsduur. Gebruik iets als 10m, 1h, 1h30m of 90 (minuten).
fade-too-short = Een fade duurt minstens 1 minuut. Gebruik iets als 10m, 1h, 1h30m of 90 (minuten).
fade-too-long = De langste fade is 3 uur. Gebruik iets als 10m, 1h, 1h30m of 90 (minuten).
# { $room } is a room name.
fade-busy = Een andere sonostune is al bezig met { $room } en heeft geen ruimte gemaakt voor de fade. Wacht tot die klaar is en probeer het opnieuw.
# { $room } is a room name. Said when something in this very sonostune has the room and does not make room (a measurement, or a profile held for a while).
fade-busy-here = { $room } is bezig met een meting of een profiel dat een tijdje wordt vastgehouden in deze sonostune. Wacht tot dat klaar is en probeer het opnieuw.
fade-already-quiet = Het volume van { $room } is 0, dus het kan niet zachter worden. Zet het volume omhoog en probeer het opnieuw.
# { $room } is a room name. Said when a fade out is asked for and no music plays.
fade-nothing-playing = Op { $room } speelt niets, dus het volume kan niet langzaam zachter worden. Start de muziek en probeer het opnieuw.
# { $room } is a room name. Said when a fade in may only run on music that plays, and no music plays.
fade-not-playing = Op { $room } speelt niets, dus de fade is niet gestart. Het volume is niet veranderd.
fade-bad-target = Het doelvolume moet tussen 1 en 100 liggen. Als het volume van { $room } 0 is, zeg dan hoe hard het moet worden, bijvoorbeeld met --to 25.
# { $room } is a room name. { $was } and { $to } are volumes (numbers).
fade-in-playing = Op { $room } speelt al muziek op volume { $was }, dat niet zachter is dan { $to }. Langzaam harder is bedoeld om zacht te beginnen. Zet de muziek eerst op pauze, of geef met --to een hoger volume.
# { $room } is a room name. { $to } and { $was } are volumes (numbers). { $length } is a time, made by the sleep-left messages.
fade-start-in = Het volume van { $room } wordt in { $length } langzaam harder, naar { $to }. Laat sonostune open tot het klaar is. Het volume was { $was }. Als de fade wordt gestopt, gaat het daarnaar terug.
# { $room } is a room name. { $from } and { $to } are volumes (numbers). { $length } is a time, made by the sleep-left messages.
fade-start-in-playing = Het volume van { $room } wordt in { $length } langzaam harder, van { $from } naar { $to }. Laat sonostune open tot het klaar is. Als de fade wordt gestopt, blijft het volume staan waar het was gekomen.
# { $room } is a room name. { $length } is a time, made by the sleep-left messages. { $was } is a volume (a number).
fade-start-out = Het volume van { $room } wordt in { $length } langzaam zachter en daarna wordt er op pauze gezet. Laat sonostune open tot het klaar is. Het volume was { $was }. Aan het eind van de fade gaat het daarnaar terug.
# Said when the speaker stopped answering. The reason from the speaker is not shown. The end of the fade says what to do.
fade-log-failed = De fade liep tegen een probleem aan en stopt.
fade-log-note-stays = Kon de notitie over de fade niet verwijderen ({ $why }). De volgende start van sonostune kijkt ernaar en zet het recht.
# { $room } is a room name. { $to } is a volume (a number).
fade-done-in = Het volume van { $room } is nu { $to }. De fade is klaar.
# { $room } is a room name. { $was } is a volume (a number).
fade-done-out = { $room } is langzaam zachter gezet en gepauzeerd. Het volume staat weer op { $was }, klaar voor de volgende keer.
# { $room } is a room name.
fade-done-out-playing = { $room } is langzaam zachter gezet, maar de muziek speelt misschien nog, dus het volume blijft op 0. Zet de muziek op pauze in de Sonos-app en zet het volume daarna weer omhoog.
# { $room } is a room name. { $was } is a volume (a number).
fade-stopped = De fade op { $room } is gestopt. Het volume staat weer op { $was }.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-stopped-left = { $now ->
    [unknown] De fade op { $room } is gestopt. Het volume kon niet worden gelezen, dus controleer het in de Sonos-app.
   *[other] De fade op { $room } is gestopt. Het volume blijft op { $now }, waar de fade was gekomen.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-stopped-limit = De fade op { $room } is gestopt. Het volume blijft op { $now }, de volumegrens van deze kamer.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-by-hand = { $now ->
    [unknown] Het volume van { $room } is veranderd tijdens de fade, dus de fade stopte. Het volume kon niet worden gelezen, dus controleer het in de Sonos-app.
   *[other] Het volume van { $room } is veranderd tijdens de fade, dus de fade stopte en liet het op { $now } staan.
  }
# { $room } is a room name.
fade-failed = De fade op { $room } stopte omdat de speaker niet antwoordde.
# { $room } is a room name. { $was } is a volume (a number).
fade-failed-back = De fade op { $room } stopte omdat de speaker niet antwoordde. Het volume staat weer op { $was }.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-failed-left = { $now ->
    [unknown] De fade op { $room } stopte omdat de speaker niet antwoordde. Het volume kon niet worden gelezen, dus controleer het in de Sonos-app.
   *[other] De fade op { $room } stopte omdat de speaker niet antwoordde. Het volume blijft op { $now }, waar de fade was gekomen.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-failed-limit = De fade op { $room } stopte omdat de speaker niet antwoordde. Het volume blijft op { $now }, de volumegrens van deze kamer.
# { $room } is a room name.
fade-internal = Er ging iets mis binnen sonostune, dus de fade op { $room } stopte. Probeer het opnieuw en start sonostune opnieuw als het weer gebeurt.
# { $room } is a room name. { $was } is a volume (a number).
fade-internal-back = Er ging iets mis binnen sonostune, dus de fade op { $room } stopte. Het volume staat weer op { $was }. Probeer het opnieuw en start sonostune opnieuw als het weer gebeurt.
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown.
fade-internal-left = { $now ->
    [unknown] Er ging iets mis binnen sonostune, dus de fade op { $room } stopte. Het volume kon niet worden gelezen, dus controleer het in de Sonos-app. Probeer het opnieuw en start sonostune opnieuw als het weer gebeurt.
   *[other] Er ging iets mis binnen sonostune, dus de fade op { $room } stopte. Het volume blijft op { $now }, waar de fade was gekomen. Probeer het opnieuw en start sonostune opnieuw als het weer gebeurt.
  }
# { $room } is a room name. { $now } is a volume (a number), the limit it was brought down to.
fade-internal-limit = Er ging iets mis binnen sonostune, dus de fade op { $room } stopte. Het volume blijft op { $now }, de volumegrens van deze kamer. Probeer het opnieuw en start sonostune opnieuw als het weer gebeurt.
# { $room } is a room name. { $now } is the volume now (a number), or the key unknown when it could not be read. Keep the key unknown. { $was } is the volume it should be. { $command } is a command, shown as it is.
fade-not-back = { $now ->
    [unknown] Het volume van { $room } kon niet worden gelezen en het hoort { $was } te zijn. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en voer uit: { $command }
   *[other] Het volume van { $room } is { $now }, niet { $was }. Controleer of de speaker aanstaat en op hetzelfde wifi-netwerk zit en voer uit: { $command }
  }
# { $room } is a room name. { $now } is a volume (a number), or the key unknown when it could not be read. Keep the key unknown. { $command } is a command, shown as it is.
fade-music-left = { $now ->
    [unknown] De fade op { $room } stopte, maar de muziek speelt misschien nog en het volume kon niet worden gelezen. Zet de muziek op pauze in de Sonos-app en voer dan uit: { $command }
   *[other] De fade op { $room } stopte, maar de muziek speelt misschien nog, dus het volume blijft op { $now }. Zet de muziek op pauze in de Sonos-app en voer dan uit: { $command }
  }
# { $room } is a room name. Said after a fade out that could not pause the music, when the volume was turned by hand.
fade-pause-music = De muziek op { $room } speelt misschien nog. Zet hem op pauze in de Sonos-app.
# What a killed fade left. { $room } is a room name.
recover-ended-fade = Een fade van het volume op { $room } is de vorige keer niet afgemaakt (sonostune werd afgesloten of de computer viel uit).
# { $before }, { $low } and { $high } are numbers.
note-bad-fade = er staan volumes in buiten 0 tot 100 of in de verkeerde volgorde ({ $before }, { $low } en { $high }), dus hij wordt niet gebruikt

# Said when Ctrl-C is pressed during a fade. Ctrl-C is a key combination: keep it.
cli-fade-stopping = stoppen en het volume terugzetten, een moment
# Said on the second Ctrl-C. Ctrl-C is a key combination: keep it.
cli-fade-waiting = het volume wordt nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.
# Said on the third Ctrl-C. { $command } is a command, shown as it is.
cli-fade-quitting = gestopt zonder het volume terug te zetten. Het wordt teruggezet de volgende keer dat je sonostune start, of voer uit: { $command }
# { $why } is the reason from the computer.
cli-fade-no-ctrlc = Kon Ctrl-C niet instellen, dus de fade kon niet beloven het volume terug te zetten en is niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.

# The window's menu. { $time } is a time, made by the sleep-left messages.
window-fade-out = langzaam zachter in { $time }
# { $time } is a time, made by the sleep-left messages. Fades up to the volume the room has now, from quiet.
window-fade-in = langzaam harder tot het volume van nu, in { $time }
# The name of the row of fade out lengths on the computer's Sleep tab. The lengths (5 min, 15 min) are buttons after it.
window-fade-out-row = Langzaam zachter in
# The name of the row of fade in lengths on the computer's Sleep tab. The lengths are buttons after it.
window-fade-in-row = Langzaam harder tot het volume van nu, in
# Under the row of fade in lengths on the computer's and the tablet's Sleep tab, while that row is greyed out because music plays.
window-fade-in-why = Zet eerst de muziek op pauze: dit begint zacht.
# { $command } is a command to type: keep it as it is. Shown when the fade in menu is greyed out because music is playing.
window-fade-in-hover = Dit begint zacht en wordt langzaam harder, tot het volume dat de kamer nu heeft. Zet de muziek eerst op pauze en probeer het daarna opnieuw.
# { $room } is a room name. { $command } is a command to type: keep it as it is. Said in the window when a fade in is asked for while music plays.
window-fade-in-playing = Op { $room } speelt al muziek. Dit begint zacht en wordt langzaam harder, dus zet de muziek eerst op pauze en probeer het daarna opnieuw.
# { $room } is a room name. Said in the window when there is no volume to fade up to.
window-fade-bad-target = Het volume van { $room } is 0, dus langzaam harder zetten kan niet. Zet het volume omhoog en probeer het opnieuw.
# The button that stops a fade that runs. It puts the volume back.
window-fade-stop = fade stoppen
# { $time } is a time, made by the sleep-left messages. Shown while a fade runs, beside the stop button.
window-fade-left = nog { $time }
# Shown when the pointer rests on the fade's time left or its stop button.
window-fade-stop-hover = Als je het venster sluit, stopt de fade en wordt het volume teruggezet.
# Said when the window or a command can't run a fade in the demo.
window-fade-demo = Fades zitten niet in de demo. Start sonostune zonder --demo om er een te proberen.

# { $room } is a room name and { $level } a volume from 0 to 100.
announce-volume-failed = Kon het volume van { $room } niet op { $level } zetten en het is nu harder dan dat, dus er is niets afgespeeld. Controleer de kamer in de Sonos-app en probeer het opnieuw.

# { $room } is a room name. { $level } is the volume it has now. { $was } is the volume it had before the announcement, which its volume limit now holds back.
announce-volume-limited = { $room } staat nu op volume { $level }, niet op { $was } zoals daarvoor, vanwege de volumegrens.

# { $room } is a room name and { $got } the volume it has now.
announce-volume-theirs = Het volume van { $room } is veranderd terwijl de aankondiging speelde, dus we hebben het op { $got } gelaten.

# { $room } is a room name.
announce-internal-room = Er ging iets mis bij het terugzetten van { $room }. Controleer de kamer in de Sonos-app.

# { $room } is a room name.
announce-leader-missing = Kon de kamer die de groep van { $room } leidt niet vinden, dus de aankondiging is daar niet gehoord. Probeer het zo meteen opnieuw.

voice-stopped = Gestopt voordat het bericht klaar was. Er is niets afgespeeld.

# The phone has no text to speech engine, found when a message was to be read out.
voice-phone-missing = Deze telefoon heeft geen tekst-naar-spraakstem om een bericht mee voor te lezen. Installeer er een uit je appwinkel (Spraakservices van Google is een bekende) en probeer het opnieuw. Er is niets afgespeeld.

# { $language } is the name of a language, such as Nederlands.
voice-phone-no-data = De stem van de telefoon heeft nog geen spraakgegevens voor { $language }. Zoek in Instellingen op "tekst-naar-spraak", open de instellingen van de stem en installeer de spraakgegevens, en probeer het opnieuw. Er is niets afgespeeld.

# { $language } is the name of a language, such as Nederlands.
voice-phone-no-language = De stem van de telefoon kan { $language } niet voorlezen. Zoek in Instellingen op "tekst-naar-spraak" en installeer er een stem voor, of kies onder Meer, Taal een andere taal voor sonostune. Er is niets afgespeeld.

voice-phone-failed = De stem van de telefoon kon het bericht niet maken. Zoek in Instellingen op "tekst-naar-spraak" en druk op de knop die een voorbeeld afspeelt. Blijft dat stil, los het dan daar op en probeer het opnieuw. Er is niets afgespeeld.

# { $room } is a room name. { $level } is the ceiling. Said in the window, which keeps the ceiling while it is open.
ceiling-set-window = Het volume in { $room } blijft niet boven { $level } staan zolang dit venster open is of de achtergronddienst draait, ook als de automatische profielen aan of uit staan. Als beide uit zijn, houdt niets de grens vast.

# { $room } is a room name. { $level } is the ceiling. Said on the phone, which has no background service.
ceiling-set-phone = Het volume in { $room } blijft niet boven { $level } staan zolang sonostune open is. Als het dicht is, houdt niets de grens vast.
# { $file } is a path. { $number } is a line number in it.
store-ceilings-bad-line = Regel { $number } van { $file } is geen grens. Het hoort een volume van 1 tot 100 te zijn, het id van de kamer en zijn naam. Herstel die regel, of verwijder het bestand en stel de grenzen opnieuw in.
# { $file } is a path. { $max } is how many rooms at most.
store-ceilings-too-many = { $file } bevat meer dan { $max } grenzen, en zoveel houdt sonostune niet bij. Verwijder uit dat bestand de grenzen van kamers die je niet meer gebruikt, of verwijder het bestand en stel de grenzen opnieuw in.
# { $why } is the reason the ceilings could not be read, with what to do.
auto-volume-kept = Het volume blijft zoals het is, omdat de volumegrenzen niet gelezen kunnen worden. { $why }
# { $room } is a room name.
cli-ceiling-already-running = Een andere sonostune let al op { $room } en bewaakt ook de grenzen. Sluit die af en probeer het opnieuw.

# { $asked } is the volume that was asked for. { $level } is the volume the alarm got. { $room } is a room name.
alarm-volume-capped = Er is voor de wekker volume { $asked } gevraagd, maar { $room } heeft een volumegrens van { $level }, dus hij gaat af op { $level }.

## The picture of a measurement

# The key to the filled square on the picture of a measurement: a band that really changed.
picture-real = echte verandering

# The key to the hollow square on the picture: a band whose change is within the measurement's own noise.
picture-noise = binnen de ruis

# The unit of the up and down scale on the picture.
picture-axis-db = dB

# The line at the bottom of the picture that anyone can post.
picture-footer = Gemaakt met sonostune

# { $file } is the file the picture was saved to.
picture-saved = De afbeelding is bewaard in { $file }.

# { $example } is a file name that ends in .png.
picture-needs-png = De afbeelding moet een .png-bestand zijn. Geef hem een naam die op .png eindigt, bijvoorbeeld { $example }, en probeer het opnieuw.

# { $file } is the file that could not be written. { $why } is the reason, as the computer says it.
picture-write-failed = Kon de afbeelding niet bewaren in { $file }: { $why }. Controleer of de map bestaat en of je er mag schrijven en probeer het opnieuw.

# The button under a measurement's chart that saves it as a picture to share.
window-measure-picture = bewaar als afbeelding

# Said when the mouse is over the picture button.
window-measure-picture-tip = Bewaar deze grafiek als afbeelding met de datum en wat er is vergeleken. De naam van je kamer en van je microfoon staan er niet in.

# { $file } is a file that is already there. The picture is not written over it.
picture-exists = Er is al een bestand op { $file } en dat is zo gelaten. Kies een andere naam voor de afbeelding, of verwijder dat bestand, en probeer het opnieuw.

# Said in the demo when a backup is asked for: the demo has no real rooms.
demo-no-backup = De demo heeft geen echte kamers, dus er valt niets te back-uppen of terug te zetten. Je eigen speakers kunnen dat wel.

## A suggestion from a measurement (src/domain/suggest.rs, src/app/suggest.rs)

# { $db } is a whole number of dB, { $hz } a frequency in Hz, { $name } the setting (the sub, bass or treble) and { $value } the level to try, for example -2.
suggest-bass-louder = Op de plek waar je mat, is de bas { $db } dB harder dan de rest van het geluid rond { $hz } Hz. Dit is maar een suggestie: probeer { $name } { $value } en meet dan opnieuw.
suggest-bass-quieter = Op de plek waar je mat, is de bas { $db } dB zachter dan de rest van het geluid rond { $hz } Hz. Dit is maar een suggestie: probeer { $name } { $value } en meet dan opnieuw.
suggest-treble-louder = Op de plek waar je mat, zijn de hoge tonen { $db } dB harder dan de rest van het geluid rond { $hz } Hz. Dit is maar een suggestie: probeer { $name } { $value } en meet dan opnieuw.
suggest-treble-quieter = Op de plek waar je mat, zijn de hoge tonen { $db } dB zachter dan de rest van het geluid rond { $hz } Hz. Dit is maar een suggestie: probeer { $name } { $value } en meet dan opnieuw.
# { $wobble } is a number of dB: how much the measurement differs from itself.
suggest-confidence = De meting verschilt op die ene plek ongeveer { $wobble } dB van zichzelf, en dit is meer dan dat. Hij kent alleen die plek: een stap verderop kan het geluid anders zijn, dus luister waar je zit. Kamers zijn zelden vlak, dus het kan ook zijn zoals jij het graag hebt.
suggest-flat = Niets in deze meting valt duidelijk genoeg op om iets mee te doen. Een verschil dat kleiner is dan de schommeling van de meting zelf (hoeveel hij van zichzelf verschilt als er niets verandert) is weggelaten. Er valt niets te proberen.
suggest-noisy = Deze meting is te rumoerig om iets te suggereren.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-other-louder = Het geluid is { $db } dB harder dan de rest rond { $hz } Hz, maar geen enkele instelling van deze speaker verandert dat deel van het geluid, dus er valt niets te proberen.
suggest-other-quieter = Het geluid is { $db } dB zachter dan de rest rond { $hz } Hz, maar geen enkele instelling van deze speaker verandert dat deel van het geluid, dus er valt niets te proberen.
# { $name } is a setting (the sub, bass or treble) and { $value } the level it is at.
suggest-at-limit = De instelling "{ $name }" staat al op { $value }, zover als hij die kant op gaat, dus daar valt niets meer te proberen.
# { $name } is the setting that was measured.
suggest-changed = De instelling "{ $name }" is veranderd na deze meting, dus hij beschrijft de speaker niet meer.
# { $command } is a command to type, keep it as it is.
suggest-none-saved = Er is nog geen bewaarde meting. Meten speelt een testgeluid in de kamer af en luistert met een microfoon. Maak er een met: { $command }
# { $skips } is lines about files that were skipped, each ending with a new line, or nothing.
suggest-skipped = { $skips }Een nieuwere meting kon niet worden gelezen, dus een suggestie uit een oudere kan onjuist zijn.
# { $name } is the setting that was suggested to be changed.
suggest-moved = De instelling "{ $name }" is veranderd sinds de suggestie werd gedaan, dus er is niets veranderd. Vraag de suggestie opnieuw.
# { $change } is what was changed, for example "sub -> -2". { $command } is a command to type, keep it as it is.
suggest-tried = Geprobeerd: { $change }. Meet opnieuw om te zien wat het deed. Om het terug te draaien, typ je: { $command }
# { $command } is a command to type, keep it as it is.
cli-suggest-try = Om het te proberen, typ je: { $command }
cli-suggest-title = EEN SUGGESTIE UIT JE LAATSTE METING
# The button under a suggestion in the window, and what it says after it was pressed.
window-suggest-try = probeer het
# { $change } is what was changed, for example "sub -> 0".
window-suggest-tried = Geprobeerd: { $change }. Meet opnieuw om te zien wat er veranderde, of druk op ongedaan maken om het terug te draaien.
suggest-old = Deze meting komt van een oudere versie van sonostune en zegt niet waar de sub, bas en hoge tonen stonden, dus een suggestie eruit kan onjuist zijn.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-dip = Het geluid is { $db } dB zachter dan de rest rond { $hz } Hz op de plek waar je mat. Zo'n smalle dip is meestal de kamer en meer bas vult hem nauwelijks, dus de knoppen blijven met rust. Probeer de speaker of je plek een beetje te verschuiven en meet dan opnieuw.
suggest-rolloff = De bovenkant van het geluid is { $db } dB zachter dan de rest, vooral rond { $hz } Hz. Dat kan de microfoon zijn en niet je kamer, dus de knop voor hoge tonen blijft met rust. Controleer met een andere microfoon voordat je iets verandert.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-bright = De bovenkant van het geluid is { $db } dB luider dan de rest, vooral rond { $hz } Hz. Dat kan de microfoon zijn en niet je kamer, dus de knop voor hoge tonen blijft met rust. Controleer met een andere microfoon voordat je iets verandert.
# The line under the chart in the window when a measurement has nothing to suggest.
window-suggest-none = Niets te suggereren uit deze meting.
# { $room } is the name of the room.
suggest-other-room = Geen enkele bewaarde meting is in { $room } gemaakt. Metingen van oudere versies zeggen niet in welke kamer ze zijn gemaakt.

# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-peak = Het geluid is { $db } dB harder dan de rest rond { $hz } Hz op de plek waar je mat. Zo'n smalle piek in de bas is vaak een kamereffect dat op deze plek zit en een stap verderop weg is, dus de knoppen blijven met rust. Probeer de meting vanaf een andere plek, of de speaker een beetje te verschuiven, en meet dan opnieuw.
# { $db } is a whole number of dB and { $hz } a frequency in Hz.
suggest-low-rolloff = De lage bas is { $db } dB zachter dan de rest van het geluid, rond { $hz } Hz en lager. Veel microfoons, vooral in laptops en telefoons, pikken lage bas niet goed op, dus dit kan de microfoon zijn en niet je kamer. De knoppen voor sub en bas blijven met rust. Controleer met een andere microfoon voordat je iets verandert.
# { $command } is a command to type, keep it as it is.
suggest-measure-again = Meet opnieuw, in een stille kamer met de microfoon op je plek: { $command }
# { $button } is the name of the measure button in the window.
suggest-measure-again-window = Meet opnieuw met de knop "{ $button }", in een stille kamer met de microfoon op je plek.
# { $days } is a whole number of days. Keep the keys one and other.
suggest-age = { $days ->
    [one] Deze meting is { $days } dag oud. Kamers en instellingen veranderen, dus hij past misschien niet meer.
   *[other] Deze meting is { $days } dagen oud. Kamers en instellingen veranderen, dus hij past misschien niet meer.
  }

# The sub helper (src/app/subfit.rs): it steps the sub through a few levels and says which is flattest.
# { $room } is a room name.
subfit-no-sub = { $room } heeft geen Sonos Sub, dus er is geen sub-niveau om te vergelijken. Voeg in de Sonos-app een sub toe aan de kamer en probeer het opnieuw.

# { $max_range } and { $max_step } are numbers.
subfit-bad-range = Hoe ver je van het niveau van de sub af gaat, is een geheel getal van 1 tot { $max_range }, en de stap is een geheel getal van 1 tot { $max_step } dat niet groter is dan dat. Kies getallen in die bereiken en probeer het opnieuw.

# { $now } is the sub level now, like +4.
subfit-nothing-to-try = De sub staat op { $now } en geen ander niveau past tussen -15 en +15 met die stap. Kies een kleinere stap en probeer het opnieuw.

# Said on two lines. { $room } is a room name. { $now } is the sub level now. { $levels } is a list of the other levels it will be tried at. { $noise } is a number of seconds. { $vol } is a volume.
subfit-intro = De sub in { $room } staat op { $now }. Dit speelt roze ruis (een gelijkmatig gesis) af en probeert hem op { $levels }, voor in totaal ongeveer { $noise } seconden ruis op volume { $vol }.
    De sub gaat aan het eind terug naar { $now }, tenzij je een uitkomst kiest. Zet de computer waar je zit en houd de kamer stil.

# { $n } and { $total } are round numbers. { $level } and { $now } are sub levels like +4.
subfit-round = Ronde { $n } van { $total }: de sub op { $level }, tegenover { $now }.

# { $level } is a sub level like +4. A column heading, short.
subfit-column = sub { $level }

# { $level } is a sub level like +4. A column heading, short: the level the sub is at now.
subfit-column-now = sub { $level } (nu)

# The label of the row that says how uneven each column is, in dB. Short.
subfit-uneven-label = oneffen

# { $from } and { $to } are frequencies in Hz.
subfit-heading = Hoe gelijkmatig het geluid is van { $from } tot { $to } Hz bij elk sub-niveau, in dB, met het gemiddelde van die banden eraf. Het getal achter de plus of min zegt hoe ver je het kunt vertrouwen. De laatste rij is hoe oneffen elk niveau is: lager is vlakker.

# { $level } is a sub level like +4. { $from } and { $to } are frequencies in Hz. { $better } is a number of dB.
subfit-winner = De sub op { $level } is het vlakst tussen { $from } en { $to } Hz. Hij is { $better } dB egaler dan de beste daarna.

# { $level } is a sub level like +4.
subfit-winner-now = De sub staat al op het vlakste niveau, { $level }. Er valt niets te veranderen.

# { $flag } is an option: keep it as it is.
subfit-no-winner = Geen duidelijke winnaar. De sub-niveaus verschillen minder dan deze meting kan onderscheiden. Vertrouw op je oren, of meet opnieuw met meer rondes ({ $flag }).
# { $low } and { $high } are sub levels, for example "+2". Said when the flattest level depends on how much the microphone is taken to roll off in the bass.
subfit-mic-may-explain = Geen duidelijke winnaar. Welk niveau het vlakst lijkt, hangt af van hoeveel de microfoon in de bas wegvalt, en een microfoon van een computer of telefoon kan dat verklaren. Het vlakste niveau ligt ergens tussen { $low } en { $high }. Meer rondes veranderen dat niet, dus vertrouw op je oren.

# { $from } and { $to } are frequencies in Hz. { $flag } is an option: keep it as it is.
subfit-too-few = De microfoon hoorde niet genoeg van { $from } tot { $to } Hz om te kunnen oordelen. Zet de microfoon dichter bij de sub, of meet iets harder ({ $flag }), en probeer het opnieuw.

# { $level } is the level that came out flattest, like +4. { $now } is the level the sub is at now.
subfit-ask = De sub op { $level } zetten? Typ y en druk op Enter om hem in te stellen. Alles anders laat hem op { $now }.

# { $now } is a sub level like +4.
subfit-left = De sub staat op { $now }, waar hij stond.

# { $level } is a sub level like +4. { $command } is a command: keep it as it is.
subfit-hint = Om de sub op { $level } te zetten, voer je { $command } uit.

# { $level } is a sub level like +4.
subfit-set = De sub staat nu op { $level }.

# { $level } is a sub level like +4. { $command } is a command: keep it as it is. { $why } is the reason, which ends the message.
subfit-set-failed = Kon de sub niet op { $level } zetten. Stel hem zelf in met { $command }. De reden: { $why }

# { $now } is a sub level like +4: what the speaker said it is at.
subfit-set-reads-other = de speaker zegt dat hij op { $now } staat

# --- a profile for a while (src/app/hold.rs)

# { $text } is what the person typed.
hold-unreadable = Kon "{ $text }" niet lezen als tijdsduur. Typ het zoals 30m, 2h of 1h30m.
hold-too-short = Dat is te kort. Gebruik minstens 1 minuut, bijvoorbeeld 30m.
# { $hours } is the longest a profile can be held, a whole number made from the program's own limit.
hold-too-long = { $hours ->
    [one] Dat is te lang: een profiel kan hooguit { $hours } uur worden vastgehouden. Gebruik een kortere tijd, bijvoorbeeld 2h.
   *[other] Dat is te lang: een profiel kan hooguit { $hours } uur worden vastgehouden. Gebruik een kortere tijd, bijvoorbeeld 2h.
  }
# { $profile } is the name of the profile, { $left } how long it stays on, made by the sleep-left messages.
hold-on = '{ $profile }' staat aan voor { $left }. Daarna komt het geluid van daarvoor terug. Alles wat je ondertussen zelf verandert, blijft zoals jij het instelde.
hold-time-up = De tijd is om.
hold-stopped = Gestopt.
# { $profile } is the name of the profile.
hold-back = Het geluid van voor '{ $profile }' is terug. Alles wat je ondertussen zelf veranderde, is gelaten zoals jij het instelde.
hold-internal-error = sonostune kreeg een interne fout. Het geluid is zo goed mogelijk teruggezet. Controleer het met sonostune status.
# { $why } is the reason from the computer.
hold-no-ctrlc = Kon Ctrl-C niet instellen, dus het profiel kon niet beloven het geluid terug te zetten en is niet gestart ({ $why }). Probeer het opnieuw, of gebruik het venster.
# Ctrl-C is a key combination: keep it.
cli-hold-intro = Laat sonostune open tot dan: het zet het geluid terug als de tijd om is. Ctrl-C beëindigt het nu en zet het geluid terug.
cli-hold-stopping = nu beëindigen en het geluid terugzetten, een moment
cli-hold-waiting = het geluid wordt nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.
cli-hold-quitting = gestopt zonder het geluid terug te zetten
window-hold-title = voor een tijdje
# The link beside the Save this sound button on the computer's Sound tab: it opens the length and the profile for a hold.
window-hold-switch = Schakel voor een tijdje
window-hold-needs-open = sonostune moet open blijven om het geluid terug te laten komen
window-hold-start = welk profiel
window-hold-length = hoe lang
# { $profile } is the name of the profile, { $left } the time left, made by the sleep-left messages.
window-hold-running = '{ $profile }' staat aan, nog { $left }
window-hold-end = nu beëindigen
window-hold-ending = Het geluid wordt teruggezet.
window-hold-tip = Wissel zo lang naar het profiel hierboven en zet daarna het geluid van daarvoor terug. Een instelling die je ondertussen zelf verandert, blijft zoals jij het instelde.

# The demo has made-up rooms, so a profile can't be held there.
demo-no-hold = De demo kan geen uren wachten. Laat --for weg om het profiel nu te proberen.

# { $command } is a command to type: keep it exactly as it is. Said after a scene ran in the demo.
demo-scene-no-undo = In de demo begint elke run weer bij de verzonnen kamer, dus er valt later niets terug te draaien. Op je eigen speaker draait { $command } een scene terug.

## Blind listening test (src/app/blind.rs, #130)
# { $min } and { $max } are numbers.
blind-bad-rounds = Het aantal rondes loopt van { $min } tot { $max }. Kies een getal in dat bereik en probeer het opnieuw.
# { $rounds } is the number of rounds asked for. { $min } and { $max } are the fewest and the most rounds.
blind-too-few-rounds = { $rounds ->
    [one] { $rounds } ronde is te weinig: bij zo weinig kan het puur toeval zijn dat alle antwoorden dezelfde kant op gaan, dus de test zou je niets kunnen vertellen. Kies een getal van { $min } tot { $max } en probeer het opnieuw.
   *[other] { $rounds } rondes zijn te weinig: bij zo weinig kan het puur toeval zijn dat alle antwoorden dezelfde kant op gaan, dus de test zou je niets kunnen vertellen. Kies een getal van { $min } tot { $max } en probeer het opnieuw.
  }
# { $name } is the name of a setting. { $list } is a list of the names of the settings that can be compared. { $command } and { $help } are commands to copy.
blind-not-able = { $name } kan niet op deze manier worden vergeleken. Deze wel: { $list }. Kies er een, bijvoorbeeld { $command }. De woorden om te typen staan in { $help }. Probeer het daarna opnieuw.
# { $name } is a setting that is on or off.
blind-values-for-switch = { $name } is aan of uit, dus er zijn geen twee waarden om te geven. Laat ze weg en probeer het opnieuw.
# { $name } is a setting with levels. { $min } and { $max } are its lowest and highest level. { $command } is a command to copy.
blind-values-needed = { $name } loopt van { $min } tot { $max }. Geef de twee niveaus om te vergelijken, bijvoorbeeld { $command }. Probeer het daarna opnieuw.
# { $raw } is what was typed. { $command } is a command to copy.
blind-values-two = We hebben twee getallen nodig om te vergelijken, bijvoorbeeld { $command }. We kregen '{ $raw }'. Probeer het opnieuw.
# { $name } is the name of a setting. { $why } says what the speaker lacks, for example "this speaker has no sub connected".
blind-setting-missing = Kan { $name } niet vergelijken: { $why }. Kies een andere instelling en probeer het opnieuw.
# { $name } is the name of a setting.
blind-cant-read = We konden niet lezen wat { $name } nu is, dus we konden het daarna niet terugzetten, en er is niets veranderd. Probeer het zo meteen opnieuw, of controleer de speaker in de Sonos-app.
# { $command } is the command that turns the sound back on.
blind-muted = De speaker is gedempt, dus je zou geen verschil horen. Tik in het venster op gedempt om het geluid weer aan te zetten, of voer { $command } uit, en probeer het opnieuw.
# Said on the phone, which has no command line.
blind-muted-phone = De speaker is gedempt, dus je zou geen verschil horen. Tik op gedempt om het geluid weer aan te zetten en probeer het opnieuw.
# { $room } is a room name.
blind-nothing-playing = In { $room } speelt niets. Start eerst wat muziek en probeer het opnieuw. sonostune start niets voor deze test, het verandert alleen de instelling terwijl jouw muziek speelt.
blind-busy-here = Iets anders in sonostune gebruikt deze kamer (een meting, automatische profielen, of het terugzetten van het geluid). Wacht even en probeer het opnieuw.
# { $room } is a room name.
blind-busy-elsewhere = Een andere sonostune gebruikt { $room }. Sluit die af en probeer het opnieuw.
# { $said } is a message about the speaker not being back.
blind-pending = { $said } Los dat eerst op en probeer het dan opnieuw.
blind-stopped-early = Gestopt voordat het begon. Er is niets veranderd.
# { $why } is the reason from the computer.
blind-note-stays = De notitie over deze test kon niet worden verwijderd ({ $why }). Dat is onschuldig en sonostune ruimt hem bij de volgende start op.
blind-internal = sonostune kreeg een interne fout tijdens de luistertest.
# { $name } is a setting. { $want } is the value it should have, for example "+2".
blind-not-verified = We konden niet controleren of { $name } weer op { $want } staat. Kijk in de Sonos-app en stel het zelf in als dat niet zo is.
# { $name } is a setting. { $got } is what it is now and { $want } what it should be, for example "+2".
blind-not-back = { $name } is { $got } en hoort { $want } te zijn. Zet het terug in de Sonos-app. Het volgende sonostune-commando probeert het ook opnieuw.
# { $round } is the number of the round. { $a } and { $b } are the values that were behind A and B, for example "+2" or "on".
# { $pick } is a key the program picks: a, b or same. Keep the keys.
blind-round = Ronde { $round }: A was { $a } en B was { $b }. { $pick ->
    [a] Je vond A mooier.
    [b] Je vond B mooier.
   *[same] Je hoorde geen verschil.
  }
# { $first } and { $second } are the two values, for example "off" and "on". The votes are numbers.
blind-tally = Stemmen voor { $first }: { $first_votes }. Stemmen voor { $second }: { $second_votes }. Geen verschil gehoord: { $same }.
# { $name } is a setting. { $value } is the value that got more votes.
blind-winner = Je gaf de voorkeur aan { $name } op { $value }.
blind-no-winner-stopped = Je stopte eerder, dus er is geen winnaar.
blind-no-winner-tie = Het was gelijk, dus er is geen winnaar.
# { $votes } is the number of votes for the value that got more, { $of } the number of votes for either value, { $value } that value. Said when a lead like that can easily come from luck.
blind-no-preference = { $of ->
    [one] Geen duidelijke voorkeur. { $votes } van { $of } stem ging naar { $value }, en dat is te weinig om toeval uit te sluiten. Doe de test opnieuw, of vertrouw op je oren.
   *[other] Geen duidelijke voorkeur. { $votes } van { $of } stemmen gingen naar { $value }, en dat is te weinig om toeval uit te sluiten. Doe de test opnieuw, of vertrouw op je oren.
  }
# { $name } is a setting. { $value } is what it is now and { $was } what it was. { $command } is a command to copy.
blind-is-kept = { $name } blijft op { $value }. Om terug te gaan naar { $was }, voer je { $command } uit.
# { $name } is a setting and { $was } the value it is back to.
blind-is-back = { $name } is terug op { $was }.

## Blind listening test, command line (src/ui/cli.rs, #130)
# { $name } is the name of a setting, { $room } a room name, { $rounds } a number.
cli-blind-intro = Luistertest voor { $name } in { $room }: { $rounds } rondes. Laat je muziek spelen. In elke ronde hoor je A, dan B, en zeg je welke je mooier vindt. We zeggen pas aan het eind welke welke was.
# { $name } is the name of a setting and { $value } what it is now, for example "on" or "+2".
cli-blind-restores = { $name } gaat terug naar { $value } als je klaar bent, tenzij je ervoor kiest de winnaar te houden.
# { $round } and { $rounds } are numbers.
cli-blind-round = Ronde { $round } van { $rounds }
# { $label } is the letter A or B.
cli-blind-listen = Luister naar { $label } en druk dan op Enter. Typ q om te stoppen.
# The letters are what you type. Keep them.
cli-blind-pick = Wat klonk beter? Typ a of b. Typ s als je geen verschil hoorde, r om ze nog eens te horen, of q om te stoppen.
# The letters are what you type. Keep them.
cli-blind-bad-answer = Typ a, b, s, r of q.
# { $name } is the name of a setting. { $value } is the winner and { $was } what it was before, for example "on" or "+2". The word yes is what you type. Keep it.
cli-blind-keep-ask = { $name } op { $value } houden? Typ yes om te houden, of druk op Enter om het terug te zetten op { $was }.
cli-blind-stopping = stoppen en je instelling terugzetten, een moment
# Ctrl-C is a key combination: keep it.
cli-blind-waiting = je instelling wordt nog teruggezet. Druk nog een keer op Ctrl-C om te stoppen zonder terugzetten.
cli-blind-quitting = gestopt zonder de instelling terug te zetten. Voer sonostune recover uit om hem terug te zetten.
# { $why } is the reason from the computer.
cli-blind-no-ctrlc = Kon Ctrl-C niet instellen, dus de test kon niet beloven je instelling terug te zetten en is niet gestart ({ $why }). Probeer het opnieuw.

## Blind listening test, review fixes (#130)
# { $why } is the reason from the computer.
blind-no-note = We konden de notitie niet opslaan waarmee sonostune je instelling na een crash terugzet ({ $why }). Daarom zijn we niet begonnen en is er niets veranderd. Controleer of je in de instellingenmap kunt schrijven en probeer het opnieuw.
cli-blind-silent = De muziek is gestopt, dus de test ligt stil. Start je muziek opnieuw en druk dan op Enter om door te gaan, of typ q om te stoppen.

## Seats: measuring more than one seat and comparing them

# { $max } is a whole number of characters. { $command } is a command to type. Keep it exactly as it is.
seat-bad-name = Een plaatsnaam moet tussen 1 en { $max } tekens lang zijn. Kies een korte naam, bijvoorbeeld: { $command }

# { $skips } is lines about files that were skipped, each ending with a new line, or nothing. { $count } is a whole number of seats. { $command } is a command to type. Keep it exactly as it is.
seats-need-two = { $count ->
    [one] { $skips }Er is { $count } plaats gemeten en vergelijken heeft er twee nodig. Zet de microfoon op de volgende plaats en voer uit: { $command }
   *[other] { $skips }Er zijn { $count } plaatsen gemeten en vergelijken heeft er twee nodig. Zet de microfoon op de volgende plaats en voer uit: { $command }
  }

# { $count } is a whole number of seats.
seats-other-room = { $count ->
    [one] { $count } plaats is in een andere kamer gemeten en is weggelaten.
   *[other] { $count } plaatsen zijn in een andere kamer gemeten en zijn weggelaten.
  }

seats-none-differ = De plaatsen klinken hetzelfde. Geen enkele band verschilt meer dan de eigen schommeling van de metingen, dus we kunnen de plaatsen niet uit elkaar houden.
seats-cant-judge = Deze bestanden komen van een oudere versie en hebben geen ruiscontrole, dus er kon niets worden beoordeeld. Meet de plaatsen opnieuw om ze te vergelijken.

# { $count } is a whole number of bands.
seats-too-quiet = { $count ->
    [one] { $count } band was te zacht om te beoordelen bij minstens één paar plaatsen. Meet opnieuw met de kamer zo stil als je kunt.
   *[other] { $count } banden waren te zacht om te beoordelen bij minstens één paar plaatsen. Meet opnieuw met de kamer zo stil als je kunt.
  }

# { $from } and { $to } are frequencies in Hz, as numbers. { $louder } and { $quieter } are seat names. { $db } is a number of dB.
seats-widest = De plaatsen verschillen het meest tussen { $from } en { $to } Hz: { $louder } is daar { $db } dB harder dan { $quieter }.
# { $hz } is a frequency in Hz, as a number. { $louder } and { $quieter } are seat names. { $db } is a number of dB.
seats-widest-one = De plaatsen verschillen het meest rond { $hz } Hz: { $louder } is daar { $db } dB harder dan { $quieter }.

# The title of the seat screen. Said in capital letters.
cli-seats-title = DE PLAATSEN, NAAST ELKAAR
# { $name } is the name of a seat. { $vol } is the volume, a number. { $file } is the name of the saved file.
cli-seats-line = { $name } is gemeten op volume { $vol } ({ $file }).
# Above the table of bands. The levels are in dB, with the overall loudness of each seat taken out.
cli-seats-table = Alleen de banden waar de plaatsen meer verschillen dan de schommeling, staan in de lijst. Niveaus zijn in dB.
# { $seat } is the name of a seat.
cli-measure-seat = Zet de microfoon op { $seat }, waar je zou zitten. De uitkomst wordt onder die naam bewaard.
# { $seat } is the name of a seat. { $next } and { $compare } are commands to type. Keep them exactly as they are.
cli-measure-seat-saved = Bewaard als de plaats { $seat }. Voor een andere plaats verplaats je de microfoon en voer je { $next } uit. Om de plaatsen te vergelijken, voer je { $compare } uit.

# Said when the seats were not all measured with the same microphone.
seats-different-mic = Deze plaatsen zijn niet met dezelfde microfoon gemeten, dus een verschil ertussen kan van de microfoon komen en niet van de plaats. Meet de plaatsen opnieuw met één microfoon.
# Said when the seats were measured with different speaker software.
seats-different-software = Deze plaatsen zijn met verschillende speakersoftware gemeten, dus een verschil ertussen kan van een update komen en niet van de plaats. Meet de plaatsen opnieuw om het zeker te weten.
seats-no-bands = Deze plaatsen hebben geen banden gemeen, dus er valt niets te vergelijken. Meet de plaatsen opnieuw met dezelfde instellingen.

## Profiles from the app icon and from an NFC tag (src/app/tag.rs)

# Said when a tag is tapped that is not one sonostune wrote, or one that is damaged. Nothing was changed.
tag-not-ours = Dit is geen sonostune-tag, of hij kan niet worden gelezen, dus er is niets veranderd. Schrijf de tag opnieuw vanuit het onderdeel Profielen van de sonostune-app.

# { $profile } is the name of a profile. Said when a tag or an icon shortcut asks for a profile that is not on this phone. Nothing was changed.
tag-no-profile = Er is geen profiel dat { $profile } heet op deze telefoon, dus er is niets veranderd. Bewaar het in de sonostune-app, of schrijf de tag opnieuw met een profiel dat je hebt.

# { $room } is the room name the tag holds. Said when it is not one of the rooms the app knows.
tag-room-unknown = sonostune kent geen kamer die { $room } heet, dus er is niets veranderd. Open sonostune één keer zodat het je kamers kan vinden, of schrijf de tag opnieuw.

# { $room } is the name of a room. Said when the room did not answer.
tag-room-unreachable = Kon { $room } niet bereiken, dus er is niets veranderd. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit als je telefoon en tik dan opnieuw op de tag.

# Writing a tag, in the window of the phone's app.
window-tag-title = Een profiel naar een NFC-tag schrijven
window-tag-tip = Schrijf dit profiel naar een tag. Als je later op de tag tikt, schakelt de kamer erover.
window-tag-hint = De tag bevat alleen de naam van deze kamer en de naam van het profiel. Erop tikken schakelt de kamer om, ook als sonostune dicht is.
# { $room } is the name of a room, { $profile } the name of a profile.
window-tag-waiting = Houd de achterkant van je telefoon tegen de tag voor { $profile } in { $room }. Houd hem stil totdat hier staat dat het klaar is.
# { $room } is the name of a room, { $profile } the name of a profile.
window-tag-done = Klaar. Tikken op deze tag schakelt { $room } naar { $profile }.
window-tag-too-small = Die tag is te klein. Gebruik een grotere, bijvoorbeeld een NTAG215, en probeer het opnieuw.
window-tag-locked = Die tag is vergrendeld, dus er is niets geschreven. Gebruik een lege tag.
window-tag-failed = De tag kon niet worden beschreven. Houd je telefoon stil tegen de tag en probeer het opnieuw.
window-tag-off = NFC staat uit. Zet het aan in de instellingen van je telefoon en probeer het opnieuw.
window-tag-cancel = annuleren

# Said when the room's name or the profile's name is too long to put on a tag.
window-tag-name-too-long = Die kamer- of profielnaam is te lang voor een tag. Gebruik een kortere naam en probeer het opnieuw.
# Said when the tag already holds something that is not from sonostune. Nothing was written.
window-tag-occupied = Op die tag staat iets anders, of sonostune kan niet zien dat hij leeg is, dus er is niets geschreven. Gebruik een lege NTAG, of een tag die je met sonostune hebt geschreven.

# Soft alarms (src/app/soft.rs) and the sleep timer with a fade (src/app/sleep.rs).
# { $length } and { $time } are times, made by the sleep-left messages.
sleep-fade-too-long = De fade ({ $length }) moet korter zijn dan de slaaptimer ({ $time }). Gebruik een kortere fade, of een langere timer.
# { $room } is a room name. { $length } and { $start } are times, made by the sleep-left messages.
sleep-fade-plan = Het volume van { $room } wordt langzaam zachter over de laatste { $length }, te beginnen over { $start }. Laat sonostune tot dan open. Als het dicht is, stopt de slaaptimer de muziek nog steeds, maar zonder fade.
# { $room } is a room name. { $command } is a command, shown as it is.
sleep-fade-stopped-waiting = Gestopt met wachten. Het volume van { $room } is niet veranderd en er komt geen fade. De slaaptimer stopt de muziek nog steeds als hij afloopt. Om de timer te annuleren, voer je uit: { $command }
# { $room } is a room name.
sleep-fade-timer-gone = De slaaptimer van { $room } is geannuleerd, dus er komt geen fade. Het volume is niet veranderd.
# { $room } is a room name.
sleep-fade-timer-changed = De slaaptimer van { $room } is veranderd terwijl sonostune wachtte, dus er komt geen fade. De timer zoals hij nu is, geldt nog steeds en het volume is niet veranderd.
# { $room } is a room name.
sleep-fade-nothing-playing = Op { $room } speelt niets, dus er komt geen fade. Het volume is niet veranderd. De slaaptimer staat nog.
# { $room } is a room name. { $why } is the reason, a whole sentence.
sleep-fade-not-run = De fade op { $room } is niet gestart, dus het volume is niet veranderd. De slaaptimer stopt de muziek nog steeds, maar zonder fade. { $why }
# { $room } is a room name.
sleep-fade-timer-still = De slaaptimer van { $room } staat nog en stopt de muziek als hij afloopt.
# Said when --fade is used without a time to fade over. { $command } is a command, shown as it is.
cli-sleep-fade-needs-time = Een fade hoort bij een slaaptijd. Geef eerst de tijd, bijvoorbeeld: { $command }
# { $command } is a command, shown as it is.
soft-nowhere-to-keep = Sonostune heeft geen instellingenmap om zachte wekkers in te bewaren, dus het kan er geen maken. Zorg dat sonostune in zijn instellingenmap mag schrijven en probeer het opnieuw. Voer { $command } uit om te zien waar die is.
# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-soft-cant-read = kan { $file } niet lezen ({ $why }). Zachte wekkers laten het volume niet stijgen totdat dat is opgelost. Verwijder dat bestand en maak de zachte wekkers opnieuw.
# { $least } is a volume (a number). { $room } is a room name.
soft-volume-low = Een zachte wekker heeft een volume van { $least } of meer nodig, zodat hij ergens naartoe kan stijgen. Een volumegrens op { $room } telt ook mee. Kies met --volume een hoger volume, of haal de grens omhoog.
# { $start } is a volume (a number).
soft-no-number = De speaker zei niet welk wekkernummer deze wekker kreeg, dus sonostune kan hem niet laten opkomen. Hij gaat af op volume { $start }, zachter dan je vroeg. Stel zijn volume in in de Sonos-app.
# { $why } is the reason from the computer.
soft-not-kept = De wekker is niet gemaakt, omdat sonostune de zachte wekker niet kon bewaren ({ $why }). Zorg dat sonostune in zijn instellingenmap mag schrijven en probeer het opnieuw.
# { $why } is the reason from the computer. { $id } is the number of an alarm. { $command } is a command, shown as it is.
soft-not-kept-alarm-stays = Sonostune kon de zachte wekker niet bewaren ({ $why }), en de wekker die het maakte (nummer { $id }) kon niet weer worden weggehaald. Hij gaat af op een lager volume dan je vroeg. Voer { $command } uit om hem te verwijderen.
# The alarm was taken away again because another sonostune held the list of soft alarms for too long.
soft-list-busy = De wekker is niet gemaakt, omdat een andere kopie van sonostune op dat moment de lijst met zachte wekkers aanpaste. Wacht even en probeer het opnieuw.
# { $asked } is the volume that was asked for. { $level } is the volume the alarm climbs to. { $room } is a room name.
soft-capped = { $room } heeft een volumegrens van { $level }, dus de wekker stijgt naar { $level } en niet naar { $asked }.
# { $to } and { $start } are volumes (numbers). { $length } is a time, made by the sleep-left messages. { $command } is a command, shown as it is.
# { $service } is a command to type: keep it exactly as it is.
soft-added = Hij begint op volume { $start } en stijgt in { $length } naar { $to } zolang sonostune draait: houd het venster open, installeer de achtergronddienst ({ $service }) of laat { $command } draaien. Zonder een van die drie gaat de wekker nog steeds af, maar alleen op volume { $start }.
# { $why } is the reason from the computer.
soft-log-cant-read = Kon de zachte wekkers niet lezen, dus bij geen enkele zachte wekker is het volume gestegen ({ $why }).
# { $room } is a room name. { $why } is the reason, a whole sentence.
soft-log-not-run = In { $room } begon een zachte wekker, maar het volume is niet gestegen. { $why }
# { $room } is a room name.
cli-soft-header = { $room } wordt in de gaten gehouden voor zachte wekkers. Laat sonostune open. Als er een wekker begint, stijgt het volume naar het volume dat je koos. Druk op Ctrl-C om te stoppen.
# { $room } is a room name. { $command } is a command, shown as it is.
cli-soft-none = In { $room } is geen zachte wekker ingesteld. Maak er een met: { $command }
# { $why } is the reason from the computer.
soft-log-cant-ask = Kon de speaker niet naar zijn wekkers of zijn klok vragen, dus bij geen enkele zachte wekker is het volume gestegen ({ $why }).
# Said when the speaker did not tell what time it is.
soft-log-no-clock = De speaker zei niet hoe laat het is, dus sonostune kan niet zien of een wekker afgaat en bij geen enkele zachte wekker is het volume gestegen.
# { $room } is a room name.
sleep-fade-computer-slept = Deze computer ging slapen terwijl sonostune wachtte, dus de fade begon niet op tijd en er komt geen fade. Het volume van { $room } is niet veranderd. De slaaptimer op de speaker wordt hierdoor niet beïnvloed.
# { $room } is a room name. Said when an alarm started over music that was already playing.
soft-log-interrupted = In { $room } begon een wekker terwijl er muziek speelde op het eigen volume van de wekker, dus sonostune kon niet zien dat hij afging en liet het volume met rust.

window-announce-text-hint = Je bericht

window-announce-say = zeg het

# Shown on the greyed out say button when no words are typed yet.
window-announce-say-tip = Typ eerst wat de speaker moet zeggen.

window-announce-sound = speel een geluid af

window-announce-sound-tip = Kies een geluidsbestand van deze computer, zoals een deurbel.

window-announce-here = deze kamer

window-announce-everywhere = alle kamers

window-announce-own-volume = eigen volume

window-announce-volume-tip = Speel de aankondiging op een eigen volume af. Een kamer met een volumegrens blijft eronder.

window-announce-room-volume = speelt op het volume van de kamer

window-announce-stop = stop

window-announce-working = Bezig met afspelen. De muziek komt terug als het klaar is.

window-announce-stopping = Stoppen en de muziek terugzetten.

window-announce-stopped = Gestopt.

window-announce-declined = Er is niets veranderd.

window-announce-crashed = Er ging iets mis in sonostune tijdens de aankondiging. Controleer het volume en de muziek in de Sonos-app.

# Said under the greyed out "say it" buttons, when a restore is open or running.
window-announce-wait-restore = Wachten tot het terugzetten klaar is.

# Said under the greyed out "say it" buttons, when a profile is held for a while.
window-announce-wait-held = Een profiel wordt een tijdje vastgehouden en verandert het geluid. Probeer het opnieuw als dat voorbij is.

# Said under the greyed out "say it" buttons, when a fade changes the volume.
window-announce-wait-fade = Een fade verandert het volume. Probeer het opnieuw als de fade klaar is.

# Said next to the volume, the fade and the profile buttons while an announcement plays and the room is put back afterwards.
window-announcing-hold = Het volume en de profielen zitten op slot zolang de aankondiging speelt. Ze komen terug als die klaar is.

# A clock rule that starts a favourite (#207).
# { $word } is +play, keep it exactly as it is.
rule-play-name = { $word } heeft de naam van een favoriet nodig, zoals: any 07:00-09:00 { $word } "Morning radio". De naam mag geen aanhalingsteken bevatten en niet met een plusteken beginnen. Zet { $word } na het profiel of +lead, en zet +volume, +light, +lock of +ceiling na de naam.

# { $word } is +volume and { $play } is +play, keep them exactly as they are.
rule-volume-needs-play = { $word } hoort alleen bij { $play }, zoals: any 07:00-09:00 { $play } "Morning radio" { $word } 15

# { $word } is +play, keep it exactly as it is.
rule-play-clock-only = { $word } werkt alleen in een regel met een tijd en zonder bron, zoals: any 07:00-09:00 { $word } "Morning radio". Een regel die de tv of de muziek volgt, kan geen andere muziek starten.

# { $word } is +play, keep it exactly as it is.
rule-play-join = { $word } kan niet in dezelfde regel staan als +join. Gebruik +lead, dan speelt deze kamer de muziek en sluiten de andere kamers aan, zoals: any 07:00-09:00 +lead Kitchen { $word } "Morning radio"

# { $name } is the name of a Sonos favourite. Follows "when ..., " in a rule.
rule-action-play = start { $name }

# { $name } is the name of a Sonos favourite and { $level } a volume from 1 to 100.
rule-action-play-volume = start { $name } op volume { $level }

# { $name } is the name of a favourite, { $room } a room, { $because } is why the rule is in charge.
auto-play-started = { $name } gestart in { $room } omdat { $because }. Het wordt gepauzeerd als de regel afloopt, als het dan nog speelt.

# { $volume } is the volume the music started at, never above the room's ceiling.
auto-play-started-volume = { $name } gestart in { $room } op volume { $volume } omdat { $because }. Het wordt gepauzeerd als de regel afloopt, als het dan nog speelt.

# { $room } is a room name and { $name } the name of a favourite.
auto-play-busy = { $room } speelt al, dus { $name } is niet gestart.

# { $name } is the name the rule asks for and { $command } is a command to type.
auto-play-missing = Er is geen favoriet met de naam { $name }, dus er is niets gestart. Bekijk de namen met { $command }, of pas de regel aan.

# { $name } is the name of a favourite.
auto-play-queue = { $name } is een afspeellijst of een album. Een regel kan alleen een zender of één nummer starten, want een afspeellijst zou de wachtrij vervangen. Er is niets gestart. Kies een andere favoriet, of speel deze zelf af.

# { $why } is a whole sentence with the reason.
auto-play-list-failed = De favorieten konden niet worden gelezen, dus er is niets gestart. { $why } Controleer of de speaker aan staat.

# { $name } is the name of a favourite, { $room } a room, { $why } a whole sentence with the reason.
auto-play-failed = { $name } wilde niet starten in { $room }. { $why } Controleer of de speaker aan staat.

# Said when a rule ends and the music it started is paused.
auto-play-paused = De regel is voorbij: de muziek die hij startte is gepauzeerd.

# Said when a rule ends and what plays is not what the rule started.
auto-play-theirs = De muziek is met rust gelaten, omdat ze veranderd is sinds de regel haar startte.

# { $why } is a whole sentence with the reason.
auto-play-pause-failed = De regel is voorbij, maar de muziek die hij startte kon niet worden gepauzeerd. { $why } We proberen het over een paar seconden opnieuw.

# { $command } is a command to type.
auto-play-final-left = De regel is voorbij, maar de muziek die hij startte speelt nog. Pauzeer haar in het venster of de Sonos-app, of voer { $command } uit.

# Part of what a note says the speaker had, joined by the list-comma message.
note-held-music = muziek die een regel startte speelde

# The note holds a digest that is not one we write, so it is not used.
note-bad-music = de notitie bevat muziek die we niet zouden hebben bewaard, dus ze wordt niet gebruikt

# The label before the name of a favourite that a rule with a time starts.
window-auto-play = start de favoriet

# Hint in the box for the name of a favourite. Leave it empty for no music.
window-auto-play-hint = Morning radio

# Hint in the box for the volume the music starts at, 1 to 100. Leave it empty to keep the volume.
window-auto-play-volume-hint = volume

# Said when the music at the end of a rule is not what the rule started, so the volume is not raised.
auto-play-volume-stays = Het volume blijft waar het is, zodat het niet luider wordt onder muziek die jij koos.

# In the list of what was left alone because it changed since: the music a rule started.
recover-item-music = de muziek

# { $word } is +days, keep it exactly as it is.
rule-days-value = { $word } heeft dagen nodig, zoals: any 06:57-08:00 +lead Kitchen { $word } weekdays, of { $word } mon,wed,fri
# { $rule } is the rule in a sentence, made by the rule-says messages. { $days } says which days, like "Mon to Fri".
rule-says-days = { $rule }, maar alleen op { $days }
# { $room } is a room name.
alarm-with-itself = { $room } is de kamer waar de wekker in staat. Noem de andere kamers die mee moeten afgaan.
# { $room } is a room name.
alarm-with-comma = De kamer '{ $room }' heeft een komma in de naam en kan hier daarom niet worden gebruikt. Hernoem hem in de Sonos-app en probeer het dan opnieuw.
# --with is a flag: keep it exactly as it is.
alarm-with-none = --with heeft de namen van andere kamers nodig, zoals: --with Kitchen, Bathroom
# --days is a flag: keep it exactly as it is.
alarm-with-once = Een wekker die één keer afgaat, kan geen andere kamers meenemen, omdat het groeperen elke week terugkomt. Voeg --days daily, --days weekdays of --days mon,wed,fri toe.
# --with and --soft are flags: keep them exactly as they are.
alarm-with-soft = --with en --soft kunnen nog niet samen worden gebruikt. Kies er een voor deze wekker.
# { $why } is the reason from the computer.
alarm-with-not-kept = De wekker is niet gemaakt, omdat sonostune de groepering niet kon bewaren ({ $why }). Zorg dat sonostune in zijn instellingenmap mag schrijven en probeer het opnieuw.
# { $why } is the reason from the computer. { $command } is a command, shown as it is.
alarm-with-not-kept-alarm-stays = Sonostune kon de groepering niet bewaren ({ $why }) en de wekker die het maakte kon niet meer worden weggehaald. Hij gaat alleen in zijn eigen kamer af. Om hem te zien, voer je uit: { $command }
# The alarm was taken away again because another sonostune held the rules file for too long.
alarm-with-list-busy = De wekker is niet gemaakt, omdat een andere kopie van sonostune op dat moment de regels aanpaste. Wacht even en probeer het opnieuw.
# { $command } is a command, shown as it is.
alarm-with-runs = De kamers doen alleen mee zolang sonostune de regels uitvoert, dus laat { $command } draaien op een computer die aan blijft. Als het niet draait, gaat de wekker alleen af in de kamers die op dat moment toevallig met hem zijn gegroepeerd.
# { $room } is the room of the alarm.
alarm-with-service = Gebruik je in plaats daarvan de achtergronddienst, dan draait die de regels alleen voor de kamer die je het laatst koos. De andere kamers komen er dus alleen bij zolang { $room } die kamer is.
# { $command } is a command, shown as it is.
alarm-with-hidden = Een andere regel geldt voor hetzelfde tijdstip en de eerste regel die past wint, dus de kamers doen misschien niet mee. Bekijk de volgorde met: { $command }
# { $command } is a command, shown as it is.
alarm-with-rule-stays = De groepering kon niet worden verwijderd. Het is een regel: bekijk je regels met { $command } en verwijder hem daar.
# Said after an alarm is removed.
alarm-with-rule-removed = De groepering is ook verwijderd.
# { $rooms } is a list of room names. It follows an alarm in the list.
cli-alarm-also = ook in { $rooms }
# It follows an alarm in the list: the alarm rings in whichever rooms are grouped with its room.
cli-alarm-also-grouped = ook in de kamers die met hem zijn gegroepeerd
# { $rooms } is a list of room names. It sits under an alarm in the window.
window-alarm-also = Gaat ook af in { $rooms }
# Under an alarm in the window: the speaker's switch is on, so it rings in whichever rooms are grouped with its room.
window-alarm-also-grouped = Gaat ook af in de kamers die met hem zijn gegroepeerd
# The hover text of the room menu in the add row.
window-alarm-with-tip = Kies andere kamers die met de nieuwe wekker afgaan. Ze voegen zich een paar minuten ervoor bij deze kamer en gaan daarna terug naar hun eigen groepen. Dat gebeurt alleen zolang sonostune de regels uitvoert.
# Said in the add row when a soft start and other rooms are both asked for, and as the hover text of the one that is switched off while the other is on.
window-alarm-soft-or-rooms = Een zachte start en andere kamers kunnen nog niet samen worden gebruikt. Zet een van de twee uit.
# { $rooms } is a list of room names. { $room } is a room name. { $minutes } is a number of minutes.
alarm-with-added = { $minutes ->
    [one] Hij gaat ook af in { $rooms }. { $minutes } minuut voordat hij begint voegen ze zich bij { $room } en daarna gaan ze terug naar hun eigen groepen.
   *[other] Hij gaat ook af in { $rooms }. { $minutes } minuten voordat hij begint voegen ze zich bij { $room } en daarna gaan ze terug naar hun eigen groepen.
  }

# { $rule } is the rule in a sentence, made by the rule-says messages. It is a rule that is switched off.
rule-says-off = { $rule } (uitgezet)
# { $on } is a key the program picks: is-on or is-off. Keep the keys.
alarm-with-rule-switched = { $on ->
    [is-on] De groepering staat weer aan.
   *[is-off] De groepering is ook uitgezet, dus de kamers doen niet mee.
  }
# { $on } is a key the program picks: is-on or is-off. Keep the keys. { $command } is a command, shown as it is.
alarm-with-rule-not-switched = { $on ->
    [is-on] De groepering kon niet worden aangezet, dus de kamers doen niet mee. Bekijk je regels met: { $command }
   *[is-off] De groepering kon niet worden uitgezet, dus de kamers doen op dat moment nog steeds mee. Bekijk je regels met { $command } en verwijder of wijzig hem daar.
  }

# { $word } is +alarm, keep it exactly as it is.
rule-alarm-value = { $word } heeft het nummer van een wekker nodig, zoals: { $word } 12. Alleen het commando alarm add --with schrijft het, dus je hebt het zelden nodig.
# Said when the speaker did not say which number the new alarm got, so no rule was made for the other rooms. { $command } is a command, shown as it is.
alarm-with-no-id = De speaker zei niet welk wekkernummer deze wekker kreeg, dus sonostune heeft de regel die de andere kamers groepeert niet toegevoegd. De wekker gaat af in deze kamer. Verwijder hem met { $command } en probeer het opnieuw, of groepeer de kamers zelf met een regel (zie sonostune auto add).
# Said under a command line that has --with before the time. --with and the example are commands: keep them exactly as they are.
cli-with-last = --with neemt elk woord erna als kamer, dus zet het als laatste, na de tijd en de andere opties, zoals: sonostune alarm add 07:00 --days weekdays --with Kitchen, Bathroom

## Window: blind test, sub helper and seats (#203)
window-section-seats = plekken
window-seats-what = dezelfde kamer op verschillende plekken
# Said when fewer than two seats are measured. There is no command in it.
window-seats-few = Om plekken te vergelijken meet je er minstens twee. Druk op "de kamer meten", typ in het vak een naam voor de plek, ga zitten waar je luistert en meet. Ga daarna naar de volgende plek, geef die een andere naam en meet opnieuw.
# { $name } is the name of a seat. { $vol } is the volume the noise played at, a number. { $when } is the date and time of the measurement.
window-seats-line = { $name } is gemeten op volume { $vol }, { $when }.
# Button: read the saved seats again.
window-seats-again = opnieuw kijken
# Label of the box where a seat is named, like sofa.
window-measure-seat = plek
# Grey example inside the empty box where a seat is named. A short name like sofa.
window-measure-seat-hint = bank
window-measure-seat-tip = Geef de plek waar je meet een naam, bijvoorbeeld bank, om de plekken daarna te vergelijken onder "plekken". Laat het leeg voor een gewone meting.
# { $max } is a whole number of characters.
window-measure-seat-bad = Een plek heet 1 tot { $max } tekens. Kies een korte naam, zoals bank, of laat het vak leeg.
# Button: step the sub through a few levels and measure each.
window-subfit-button = zoek het beste subniveau
window-subfit-tip = Speelt de ruis op een paar subniveaus na elkaar af en zegt welk niveau het best bij de balk past. De sub gaat aan het eind terug naar waar hij stond.
# Heading above the chart of the sub at each level.
window-subfit-title = de sub op elk niveau
window-subfit-chart = Elke lijn is het geluid over de bas op één subniveau, met het gemiddelde eruit gehaald. Hoe vlakker de lijn, hoe beter de sub en de balk bij elkaar passen.
# Said when no sub level is clearly the flattest. There is no option to type in it.
window-subfit-no-winner = Geen duidelijke winnaar. De subniveaus verschillen minder dan deze meting kan onderscheiden. Vertrouw op je oren, of draai de hulp opnieuw met de kamer zo stil mogelijk.
window-subfit-too-few = De microfoon hoorde te weinig van de bas om te kunnen oordelen. Zet de computer dichter bij de sub, of zet het volume iets harder, en probeer het opnieuw.
# Button: set the sub to the level that came out best. { $level } is a sub level like +4.
window-subfit-use = gebruik dit niveau ({ $level })
# Button: keep the sub as it is and hide the result.
window-subfit-leave = laat de sub zoals hij is
# { $was } is the sub level the helper started at. { $now } is the level it is at now.
window-subfit-moved = De sub stond op { $was } toen de hulp begon en staat nu op { $now }, dus het resultaat klopt niet meer. Draai de hulp opnieuw.
# { $was } is a sub level like +4: where the sub is again.
window-subfit-done = De subhulp is klaar en de sub staat weer op { $was }. Er verandert niets totdat je op "gebruik dit niveau" drukt.
# { $level } is a sub level like +4. { $why } is the reason, which ends the message.
window-subfit-set-failed = De sub kon niet op { $level } worden gezet. Zet hem met de subschuif in het venster. De reden: { $why }
window-subfit-lost = Het deel dat de sub instelt is zonder antwoord gestopt. Kijk op de subschuif waar hij staat en zet hem zelf goed als dat niet klopt.
window-subfit-demo = De demo heeft geen microfoon, dus de subhulp heeft niets om mee te luisteren. Verbind met een echte speaker om het te proberen.
window-section-blind = blinde test
window-blind-what = wat klinkt beter, zonder te weten wat wat is
# Button: open the questions before a blind listening test starts.
window-blind-open = blinde test klaarzetten
# Heading of the box that asks before the test starts.
window-blind-title = dit schakelt je geluid om terwijl je luistert
# { $name } is the name of a setting. { $rounds } is a number of rounds. { $was } is what the setting is now, for example "on" or "+2".
window-blind-explain = Je muziek blijft spelen en sonostune schakelt { $name } tussen twee waarden. In elk van de { $rounds } rondes hoor je A, dan B, zo vaak je wilt, en zeg je wat je beter vindt. Het speelt zelf niets af, dus start eerst je muziek. Pas aan het eind zie je wat wat was. { $name } gaat terug naar { $was } als je klaar bent of stopt, tenzij je de winnaar houdt.
# Label before the settings to compare.
window-blind-pick = vergelijk
# Label before the number of rounds.
window-blind-rounds = rondes
# Button: start the blind test.
window-blind-start = start de test
window-blind-busy = Iets anders gebruikt deze kamer (een meting, of het terugzetten van het geluid). Wacht tot het klaar is en probeer het dan opnieuw.
# Shown while the test gets ready.
window-blind-starting = de test start
# { $round } and { $rounds } are numbers of rounds.
window-blind-round-listen = Ronde { $round } van { $rounds }. Druk op A en B om naar allebei te luisteren, zo vaak je wilt.
# { $round } and { $rounds } are numbers of rounds.
window-blind-round-pick = Ronde { $round } van { $rounds }. Wat klonk beter? Druk op "dit vind ik mooier" terwijl het speelt, of schakel opnieuw om te vergelijken.
# Button: the first of two things to listen to. Keep it short, one letter.
window-blind-a = A
# Button: the second of two things to listen to. Keep it short, one letter.
window-blind-b = B
# Button: you prefer what plays now.
window-blind-like = dit vind ik mooier
# Button: you hear no difference between A and B.
window-blind-same = geen verschil
# Button: stop the test and put the setting back.
window-blind-stop = stop de test
window-blind-silent = De muziek stopte, dus de test wacht. Start je muziek weer en druk dan op de knop om door te gaan, of stop de test.
# Button: the music plays again, carry on with the test.
window-blind-resume = ga door
# Shown while the test stops and puts the setting back.
window-blind-ending = je instelling wordt teruggezet, een moment
# Shown at the top of the blind test's result on the phone when the text is large, because the buttons to choose are below the screen.
window-blind-answers-below = De knoppen om te kiezen staan onder de uitslag. Scrol omlaag.
# Button: keep the winner. { $value } is the winning value, for example "on" or "+2".
window-blind-keep = houd { $value }
# Button: put the setting back. { $was } is what it was, for example "on" or "+2".
window-blind-putback = zet terug naar { $was }
# Button: the test found no winner; close the question.
window-blind-ok = ok
# Button: hide the result of the last test.
window-blind-close = sluiten
# { $name } is a setting. { $value } is what it is now and { $was } what it was.
window-blind-kept = { $name } blijft op { $value }. Om terug te gaan naar { $was } druk je op ongedaan maken.
window-blind-lost = De luistertest is zonder antwoord gestopt. Je instelling staat misschien nog omgeschakeld. Kijk er in sonostune naar, zet hem zelf terug en probeer het opnieuw.
# Said on a button that is off because a blind listening test has the room.
window-measure-blind-busy = Een blinde test gebruikt deze kamer. Maak hem af of stop hem en probeer het dan opnieuw.

# { $to } and { $start } are volumes (numbers). { $length } is a time, made by the sleep-left messages. Said in the window after a soft alarm is made.
soft-added-window = Hij begint op volume { $start } en stijgt in { $length } naar { $to }, maar alleen zolang dit venster open is of de achtergronddienst draait. Zonder die twee gaat de wekker nog steeds af, maar alleen op volume { $start }, zachter dan je vroeg.

# { $to } and { $start } are volumes (numbers). { $length } is a time. Said on the phone, which has no background service.
soft-added-phone = Hij begint op volume { $start } en stijgt in { $length } naar { $to }, maar alleen zolang sonostune open is. Als het dicht is, gaat de wekker nog steeds af, maar alleen op volume { $start }, zachter dan je vroeg.
# The choice next to the add button for a soft alarm. { $time } is a time, made by the sleep-left messages.
window-alarm-soft = zacht beginnen, over { $time }
# Shown under the alarm row while the soft choice is on.
window-alarm-soft-note = Een zachte wekker begint stil en stijgt naar zijn volume, maar alleen zolang sonostune open is of de achtergronddienst draait. Zonder die twee gaat de wekker nog steeds af, maar alleen op het beginvolume, zachter dan je vroeg.

# Said on the phone, which has no background service.
window-alarm-soft-note-phone = Een zachte wekker begint stil en stijgt naar zijn volume, maar alleen zolang sonostune open is. Als het dicht is, gaat de wekker nog steeds af, maar alleen op het beginvolume, zachter dan je vroeg.
# The choice in the sleep menu. { $time } is a time, made by the sleep-left messages.
window-sleep-fade = langzaam zachter over de laatste { $time }
# Shown when the pointer rests on the sleep fade choice.
window-sleep-fade-tip = De fade werkt alleen zolang sonostune open is. Als je het sluit, stopt de slaaptimer de muziek nog steeds, maar zonder fade.
# Shown beside the stop button while a sleep timer with a fade waits for its fade.
window-sleep-fade-waiting = langzaam zachter aan het eind
# Shown when the pointer rests on the stop button of a sleep timer with a fade.
window-sleep-fade-stop-hover = Als je dit stopt of het venster sluit, stopt de fade. De slaaptimer op de speaker blijft staan en stopt de muziek nog steeds.
# The label of the box for a rule's volume ceiling, in the rule form.
window-auto-ceiling = volumegrens
# Hint in the ceiling box. Leave it empty for no ceiling.
window-auto-ceiling-hint = geen
# Shown when the pointer rests on the ceiling box.
window-auto-ceiling-tip = Zolang deze regel past, wordt een volume boven dit getal, van 1 tot 100, omlaag gezet. Dit gebeurt alleen zolang sonostune draait. Laat het leeg voor geen grens.
# Said in the window when a sleep timer with a fade is stopped while it waits for the fade.
window-sleep-fade-stopped = De fade is gestopt. De slaaptimer op de speaker blijft staan en stopt de muziek nog steeds, zonder fade.
# Said in the window when a time is picked with the fade choice on while a fade by hand runs.
window-sleep-fade-skipped = Er loopt een fade, dus de slaaptimer is ingesteld zonder fade. Stop de fade en kies de tijd opnieuw om allebei te krijgen.
# Shown when the pointer rests on the sleep fade choice while it is greyed out.
window-sleep-fade-busy = Er loopt al een fade of er wacht er een. Stop die eerst en probeer het dan opnieuw.
# Shown beside the stop button while the volume of a sleep timer with a fade is going down, in the last part of the timer.
window-sleep-fade-now = wordt nu langzaam zachter
# Shown in the window when the part that brings soft alarms up crashed. It does not start again until the window is opened again.
window-soft-climb-stopped = Een zachte wekker is gestopt met stijgen door een probleem in sonostune. Sluit het venster en open het opnieuw om hem weer te starten. Tot dan gaat een zachte wekker af op zijn stille beginvolume.

# The newest-version check (src/app/version.rs, #211). { $current } is the version the person runs and { $latest } the newest published one, like 0.5.0.
version-newer = Er is een nieuwere versie van sonostune: { $latest }. Jij hebt { $current }.

# Said when this is the newest version. { $current } is the version, like 0.4.0.
version-same = Je hebt de nieuwste versie van sonostune, { $current }.

# Said when the person runs a version that is newer than the newest published one, for example a test build.
version-ahead = Je hebt versie { $current }. De nieuwste gepubliceerde versie is { $latest }, dus die van jou is een nieuwere testversie en er valt niets bij te werken.

# The title above what is new in a version. { $latest } is the version, like 0.5.0.
version-notes-title = Wat is er nieuw in { $latest }:

# Where to download. { $url } is a web address, kept as it is.
version-page = Je kunt hem downloaden via { $url }.

# Said with the download page: the program only shows the page and changes nothing on this computer.
version-do-it-yourself = sonostune downloadt en installeert zelf niets. Open de pagina, download het bestand voor je computer en zet het op de plek van het oude.

# Said when the published version could not be read as a version number. { $tag } is what GitHub sent, { $url } is the page to look at.
version-unreadable = GitHub stuurde de versie "{ $tag }", die sonostune niet kan vergelijken met die van jou. Open { $url } om zelf de nieuwste versie te zien.

# Said when GitHub could not be reached.
version-offline = sonostune kon GitHub niet bereiken om naar een nieuwe versie te zoeken. Controleer of deze computer online is en probeer het opnieuw.

# Said when GitHub answered with an error. { $code } is the number it sent, like 503.
version-github-busy = GitHub antwoordt nu niet (het zei { $code }). Wacht een paar minuten en probeer het dan opnieuw.

# Said when GitHub's answer was not what the program expected. { $url } is the page to look at.
version-github-odd = Het antwoord van GitHub was niet wat sonostune verwachtte. Probeer het later opnieuw, of open { $url } om zelf te kijken.

# Said by "sonostune version". { $version } is the version, like 0.4.0.
version-line = sonostune { $version }

# A hint under the version. { $command } is the command to type, kept as it is.
version-check-hint = Wil je weten of er een nieuwere versie is? Voer { $command } uit.

# The window's footer: the button that asks GitHub for the newest version, and its hover text.
window-check-version = Zoek een nieuwe versie

window-check-version-tip = Vraagt GitHub één keer, alleen als je erop drukt. Er wordt niets gedownload of geïnstalleerd.

window-version-asking = GitHub wordt gevraagd, een ogenblik.

# Opens the web page where the newest version is downloaded.
window-version-open = Open de downloadpagina

# Said in the window when the question could not be finished, so the button works again.
window-version-failed = Er ging iets mis bij het vragen aan GitHub. Druk nog een keer op de knop om het opnieuw te proberen.

# Said when GitHub has no release to show (answer 404). { $url } is the page to look at.
version-no-release = GitHub zegt dat er nog geen release is om te tonen. Probeer het later opnieuw, of open { $url } om zelf te kijken.

# Said when GitHub asks to be asked less often (answer 403 or 429).
version-github-wait = GitHub vraagt om even te wachten voordat je opnieuw vraagt. Probeer het over ongeveer een uur opnieuw.

# Said when GitHub did not answer in time.
version-timeout = GitHub antwoordde niet op tijd. Controleer of deze computer online is en probeer het opnieuw.

# The background service (#199). { $command } is a command to type: keep it exactly as it is.
service-install-done = De achtergronddienst is geïnstalleerd en draait. Hij start bij elke aanmelding en houdt je regels, volumegrenzen en zachte wekkers draaiend als sonostune dicht is, en de geschiedenis als die aan staat. Typ dit om hem weg te halen: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-install-already = De achtergronddienst is al geïnstalleerd, dus er is niets veranderd. Typ dit om hem weg te halen: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-install-moved = De achtergronddienst was ingesteld voor een andere kopie van sonostune. Hij start nu deze, en hij draait. Typ dit om hem weg te halen: { $command }

service-remove-none = De achtergronddienst is niet geïnstalleerd, dus er valt niets weg te halen.

# { $command } is a command to type: keep it exactly as it is.
service-remove-done = De achtergronddienst is gestopt en weggehaald. Regels, grenzen en zachte wekkers werken weer alleen als sonostune open is. Typ dit om hem opnieuw te installeren: { $command }

service-status-running = De achtergronddienst draait. Hij houdt je regels, volumegrenzen en zachte wekkers draaiend, en de geschiedenis als die aan staat.

# { $command } is a command to type: keep it exactly as it is.
service-status-by-hand = De achtergronddienst draait, maar is met de hand gestart en stopt als die terminal dichtgaat. Typ dit om hem bij elke aanmelding te starten: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-status-running-moved = De achtergronddienst draait, maar die van de aanmelding wijst naar een andere kopie van sonostune. Typ dit om hem hierheen te laten wijzen: { $command }

service-status-off = De achtergronddienst is geïnstalleerd, maar draait nu niet. Hij start bij je volgende aanmelding.

# { $command } is a command to type: keep it exactly as it is.
service-status-moved = De achtergronddienst is geïnstalleerd, maar wijst naar een andere kopie van sonostune (misschien is de app verplaatst). Typ dit om hem hierheen te laten wijzen: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-status-none = De achtergronddienst is niet geïnstalleerd, dus regels, grenzen en zachte wekkers stoppen als sonostune dichtgaat. Typ dit om hem te installeren: { $command }

# { $minutes } is how many minutes of the pause are left. { $command } is a command to type: keep it exactly as it is.
service-status-paused = { $minutes ->
    [one] Hij staat nog één minuut op pauze. Typ dit om de pauze nu te beëindigen: { $command }
   *[other] Hij staat nog { $minutes } minuten op pauze. Typ dit om de pauze nu te beëindigen: { $command }
  }

# One line in the window, shown while a background service runs.
service-window-running = De achtergronddienst draait: regels, grenzen en zachte wekkers blijven werken als dit venster dicht is.

# One line in the window, shown while no background service runs. { $command } is a command to type: keep it exactly as it is.
service-window-off = De achtergronddienst is uit: regels, grenzen en zachte wekkers stoppen als dit venster dichtgaat. Typ dit om ze draaiend te houden: { $command }

# { $most } is the longest pause in minutes.
service-pause-length = Een pauze duurt 1 tot { $most } minuten. Probeer een aantal minuten daarbinnen.

# { $minutes } is the length of the pause in minutes. { $command } is a command to type: keep it exactly as it is.
service-pause-done = { $minutes ->
    [one] De achtergronddienst staat één minuut op pauze. Hij laat de kamers los en zet het geluid terug. Typ dit om de pauze eerder te beëindigen: { $command }
   *[other] De achtergronddienst staat { $minutes } minuten op pauze. Hij laat de kamers los en zet het geluid terug. Typ dit om de pauze eerder te beëindigen: { $command }
  }

service-resume-done = De pauze is voorbij. De achtergronddienst neemt de kamers weer over.

service-resume-none = De achtergronddienst stond niet op pauze, dus er is niets veranderd.

# { $room } is a room name. { $command } is a command to type: keep it exactly as it is.
service-keeps-room = De achtergronddienst zorgt al voor { $room }, dus hier is niets gestart. Hij houdt de regels en grenzen draaiend en leest ze opnieuw als ze veranderen. Typ dit om de kamer zelf even te gebruiken: { $command }

service-already-running = De achtergronddienst draait al op deze computer. Er draait er maar één tegelijk.

service-no-rooms = De achtergronddienst kent je speakers nog niet. Open één keer het venster, of typ een willekeurig sonostune-commando, zodat hij je kamers leert kennen. Hij kijkt om de paar seconden opnieuw.

# { $room } is a room name. { $said } is what happened there, as a sentence.
service-room-said = { $room }: { $said }

# { $room } is a room name. { $remove } and { $install } are commands to type: keep them exactly as they are.
service-worker-fell = Er ging iets mis met de zachte wekkers of de geschiedenis in { $room }, en ze zijn gestopt. De regels en grenzen blijven draaien. Typ { $remove } en daarna { $install } om ze opnieuw te starten.

service-run-header = De achtergronddienst draait. Hij houdt regels, volumegrenzen, zachte wekkers en de geschiedenis voor je kamers draaiend. Druk op Ctrl-C om hem te stoppen.

service-run-stopping = De achtergronddienst wordt gestopt en het geluid wordt teruggezet.

service-cant-find-program = Ik kon niet vinden waar sonostune staat. Start het met het volledige pad en probeer het opnieuw.

# { $file } is a file. { $why } is the reason from the computer, for example "disk full".
service-cant-write = Ik kon { $file } niet schrijven ({ $why }). Controleer of je daar mag schrijven en probeer het opnieuw.

# { $file } is a file. { $why } is the reason from the computer.
service-cant-remove = Ik kon { $file } niet weghalen ({ $why }). Controleer of je het mag wijzigen en probeer het opnieuw.

# { $program } is the name of a program of the system. { $why } is the reason from the computer.
service-cant-run = Ik kon { $program } niet starten ({ $why }). Controleer of het op deze computer werkt en probeer het opnieuw.

# { $program } is the name of a program of the system. { $said } is what it said. { $command } is a command to type: keep it exactly as it is.
service-system-said = { $program } accepteerde het niet: { $said } Probeer het opnieuw, of typ { $command } om te zien hoe het ervoor staat.

service-no-home = Ik kon je thuismap niet vinden, dus de achtergronddienst kan niet worden geïnstalleerd. Controleer of je als gewone gebruiker bent aangemeld en probeer het opnieuw.

# { $command } is a command to type: keep it exactly as it is.
service-unsupported = De achtergronddienst kan op dit systeem niet worden geïnstalleerd. Laat sonostune open staan, of draai hem met de hand: { $command }

# { $command } is a command to type: keep it exactly as it is.
service-install-repaired = De achtergronddienst was geïnstalleerd maar niet geladen, dus hij draaide niet. Nu is hij geladen. Typ dit om hem weg te halen: { $command }

service-remove-killed = Hij stopte niet op tijd, dus is hij met geweld beëindigd.

# { $command } is a command to type: keep it exactly as it is.
service-status-unloaded = De achtergronddienst is geïnstalleerd, maar niet geladen, dus hij draait niet. Typ dit om hem te laden: { $command }

# { $room } is the name of the room the rules follow (the one used last).
service-status-room = De regels volgen { $room }.

# One line in the window, shown while a background service runs. { $room } is the room the rules follow.
service-window-running-room = De achtergronddienst draait: regels, grenzen en zachte wekkers blijven werken als dit venster dicht is. De regels volgen { $room }.

# Said in the window when the background service has the room. { $room } is a room name.
service-keeps-room-window = De achtergronddienst zorgt voor { $room }, dus de regels en grenzen blijven draaien en dit venster laat ze aan hem over.

# Said after service-remove-killed when every room was fine.
service-remove-killed-clean = Er hoefde niets teruggezet te worden.
# Said after the service ended by itself when a note was still left in a room. The lines of what was put back follow.
service-remove-left = Hij is gestopt, maar had niet alles zelf teruggezet. Dit is nu gedaan:

service-bad-path = De plek waar sonostune staat heeft een regeleinde of een ander besturingsteken in de naam, dus het kan niet worden ingesteld om bij het aanmelden te starten. Zet sonostune in een map met een gewone naam en probeer het opnieuw.

service-install-unsteady-volume = Let op: sonostune staat op een schijfkopie of een externe schijf. Als die wordt uitgeworpen, werkt de dienst niet meer. Zet sonostune ergens vast neer (bijvoorbeeld in de map Programma's) en typ dan nogmaals { $command }.

service-install-unsteady-downloads = Let op: sonostune staat in de map Downloads. Als het wordt verplaatst of opgeruimd, werkt de dienst niet meer. Zet sonostune ergens vast neer (bijvoorbeeld in de map Programma's) en typ dan nogmaals { $command }.

service-install-unsteady-build = Let op: sonostune staat in een bouwmap. Een nieuwe bouw vervangt het, en dan werkt de dienst niet meer. Kopieer sonostune naar een vaste plek en typ dan nogmaals { $command }.

# Said once when a job (a measurement, a restore, a move) waits for the background service to let go of a room.
service-asking = De achtergronddienst wordt gevraagd ruimte te maken. Een moment.

# De dienst kijkt wie er op het adres van een kamer antwoordt voordat hij iets verandert (#244).
guard-other-speaker = Waar { $room } eerst was antwoordt nu een andere speaker, dus daar wordt niets veranderd.
guard-not-confirmed = { $room } zei niet welke speaker het is, dus er wordt voorlopig niets veranderd.
guard-room-not-found = Sonostune kon niet nagaan welke speaker { $room } is, dus er wordt niets veranderd. Kijk of de speaker aan staat en op hetzelfde wifi zit.
recover-other-speaker = Sonostune had het geluid in { $room } veranderd en stopte voordat het teruggezet was. Waar { $room } eerst was antwoordt nu een andere speaker, dus er is niets teruggezet. Wat veranderd is wordt bewaard en teruggezet zodra { $room } daar weer antwoordt. Open het sonostune-venster, of typ { $command }, zodat sonostune { $room } opnieuw vindt.
service-moved = Waar { $room } eerst was antwoordt nu een andere speaker, dus de achtergronddienst verandert daar niets. De dienst zoekt { $room } zelf op. Lukt dat niet, open dan het sonostune-venster, of typ { $command }.
# Wat de achtergronddienst niet kon terugzetten, getoond tot iemand het gezien heeft.
service-left-old = { $room }: sonostune veranderde het geluid { $age } geleden en kon het niet terugzetten. Veranderd was: { $held }. Dat is te lang geleden om zelf iets terug te zetten, dus { $room } blijft zoals het is. Open de Sonos-app en stel { $room } in zoals je het wilt hebben.
service-left-unusable = { $room }: sonostune had bewaard wat het veranderde, maar dat was niet te lezen, dus er is niets teruggezet. Klinkt { $room } niet zoals je het achterliet, open dan de Sonos-app en kijk het na.
service-left-moved = { $room }: waar { $room } eerst was antwoordt nu een andere speaker, en sonostune kon niet vinden waar { $room } nu is. De achtergronddienst verandert daar niets tot het wel gevonden is. Open het sonostune-venster, of typ { $command }, zodat het je kamers opnieuw zoekt. Had sonostune het geluid in { $room } veranderd, kijk dan in de Sonos-app.
service-left-title = De achtergronddienst heeft je nodig bij dit:
service-left-once = Dit zie je maar één keer. De volgende keer dat je kijkt is het weg.
window-service-left-ok = Begrepen
recover-left-not-kept = Sonostune kon geen bericht voor je bewaren over { $room }. Misschien is de schijf vol, of mag sonostune niet schrijven in zijn instellingenmap. Maak ruimte vrij of kijk de rechten van die map na. Sonostune houdt vast wat het vond en probeert het zelf opnieuw.
recover-left-busy = Sonostune kon nu even geen bericht voor je bewaren over { $room }, omdat een andere sonostune de lijst gebruikte. Er gaat niets verloren. Sonostune houdt vast wat het vond en probeert het zo zelf opnieuw. Blijft dit gebeuren, sluit dan de andere sonostune-vensters en -opdrachten.
service-left-not-cleared = Sonostune kon dat bericht niet weghalen, dus het blijft staan. Probeer het zo nog een keer. Lukt het steeds niet, kijk dan of sonostune mag schrijven in zijn instellingenmap.
window-play-idle = Er speelt niets
window-play-idle-hint = Start een favoriet of speel iets af in de Sonos-app. Het verschijnt dan hier.
window-play-tv = Geluid van de tv
window-profile-changed = Geluid staat nu op { $name }.
window-lost-choose = Kies een andere kamer
window-lost-measuring = Als je deze kamer verlaat, stopt de meting of test die loopt. Daarna probeert sonostune het geluid terug te zetten. Is de speaker dan nog niet te bereiken, kies deze kamer dan later opnieuw: sonostune probeert het dan nog een keer.
window-tv-check = Geen geluid? Dit kun je nakijken

## The phone's pages under More (#284)

# The names over the three groups of rows in More on the phone. Short: they are labels.
window-phone-group-speaker = speaker

window-phone-group-app = deze app

window-phone-group-measure = meten

# The switch at the end of the list in More that shows the extra features. Off until a person turns it on. Short: it is a label.
window-expert-title = Expertinstellingen

# The line under the switch "Expert settings": what the switch brings up on this device. { $parts } is the list of those parts, already joined, each one a message of its own.
window-expert-help = Zichtbaar als dit aan staat: { $parts }.

# Three or more parts joined, with the comma before "and". { $rest } is the parts before the last one, already joined.
window-expert-list-last = { $rest } en { $last }

# The parts the switch "Expert settings" brings up. Each one is an action that finishes the line under the switch, and is joined with the others.
window-expert-item-measure = de kamer meten
window-expert-item-play-files = een bestand, map of link afspelen
window-expert-item-play-link = een link afspelen
window-expert-item-music = de muziekbibliotheek gebruiken
window-expert-item-share = een profiel delen
window-expert-item-nfc = een profiel naar een NFC-tag schrijven
window-expert-item-light = het statuslampje in een regel instellen
window-expert-item-lock = het aanraakslot in een regel instellen

# The title over the box where a person pastes a profile that somebody sent them. It stays with the switch "Expert settings" off.
window-import-title = Een profiel gebruiken dat iemand je stuurde

# The word at the right of the Alarms row in More. { $count } is how many alarms are on.
window-phone-more-alarms-on = { $count ->
    [0] Allemaal uit
   *[other] { $count } aan
  }

# The word at the right of the Alarms row in More when the speaker has no alarms at all.
window-phone-more-alarms-none = Geen

# The word at the right of the Automatic profiles row in More. { $count } is how many rules there are.
window-phone-more-rules = { $count ->
    [one] { $count } regel
   *[other] { $count } regels
  }

# The name of the page that measures the room, and of its row in More. Short: it is a label.
window-phone-measure = de kamer meten

# The name of the page where the language is chosen, and of its row in More. Short: it is a label.
window-phone-language = taal

window-phone-language-tip = Kies de taal van sonostune.

# The name of the page that says a message out loud in the room, and of its row in More. Short: it is a label.
window-phone-say = zeg iets

window-phone-say-tip = Laat de speaker een bericht hardop zeggen en zet daarna de muziek terug.

# The way back at the top of the seats page and the blind test page: the name for a screen reader.
window-phone-back-to-measure = Terug naar de kamer meten

# What a screen reader hears for the Remove beside an alarm. { $time } is the time of the alarm, like 07:30.
window-phone-alarm-remove-about = Verwijder de wekker van { $time }

# The title of the question before an alarm is removed.
window-phone-alarm-remove-title = Deze wekker verwijderen?

# The question before an alarm is removed. { $alarm } is its time and days, like 07:30, weekdays.
window-phone-alarm-remove-question = De wekker van { $alarm } verwijderen? Dit kun je niet terugdraaien.

# The name over the form for a new alarm on the phone, and the names of its fields. Short: they are labels.
window-phone-alarm-new = nieuwe wekker

window-phone-alarm-time = tijd

# What a screen reader says for the box where the time of a new alarm is typed (on the computer, where the box has no label beside it).
window-alarm-time-name = Tijd van de nieuwe wekker

window-phone-alarm-days = dagen

window-phone-alarm-plays = wat er speelt

window-phone-alarm-with = gaat ook af in

# The favourites page on the phone when the speaker has none.
window-phone-favourites-none = Nog geen favorieten. Voeg ze toe in de Sonos-app en kom dan terug.

# What a screen reader hears for the Play beside a favourite. { $title } is the name of the favourite.
window-phone-favourite-play-about = Speel { $title } af

# The small actions under a favourite that can wait in the queue (a playlist, an album, a song). Short: they are labels.
window-play-next = hierna afspelen
window-add-to-queue = aan de wachtrij toevoegen
# { $title } is the name of a favourite.
window-play-next-tip = Zet { $title } in de wachtrij om hierna af te spelen. Met shuffle aan bepaalt de speaker wanneer. Er wordt niets gestart of gestopt.
window-add-to-queue-tip = Zet { $title } achteraan de wachtrij. Er wordt niets gestart of gestopt.
# What a screen reader hears for the small actions beside a favourite. { $title } is the name of the favourite.
window-phone-favourite-next-about = Speel { $title } hierna af
window-phone-favourite-add-about = Zet { $title } achteraan de wachtrij

# The quiet word beside Play on a favourite that can wait in the queue. It opens play next and add to the queue under the favourite. One short word.
window-favourite-queue = wachtrij
# { $title } is the name of a favourite.
window-favourite-queue-tip = Toont hierna afspelen en aan de wachtrij toevoegen voor { $title }.
# What a screen reader hears for that word. { $title } is the name of the favourite.
window-phone-favourite-queue-about = Wachtrij-opties voor { $title }
# Under the open actions of a favourite while it is being put in the queue. { $title } is the name of the favourite.
window-favourite-adding = { $title } wordt aan de wachtrij toegevoegd.

# The name over the list of automatic rules on the phone. Short: it is a label.
window-phone-auto-rules = regels

# The automatic profiles tab of the computer's window when there are no rules yet. The form for a new rule is under the list.
window-auto-no-rules-yet = Nog geen regels. Kies bij nieuwe regel waar je naar luistert en een profiel, en druk op regel toevoegen.

# The automatic profiles page on the phone when there are no rules and this device can't make clock rules. On a computer this is a window narrower than the form needs.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-auto-none = { $device ->
    [computer] Nog geen regels. Maak het venster breder om een regel voor de tv of voor muziek toe te voegen.
    [tablet] Nog geen regels. Maak het venster breder om een regel voor de tv of voor muziek toe te voegen.
   *[phone] Nog geen regels. Regels voor de tv en voor muziek maak je in het venster op een computer.
}

# A rule of the automatic profiles that this speaker can never fire. { $rule } is the rule in words.
window-phone-auto-rule-never = { $rule } (wordt nooit uitgevoerd)

# What a screen reader hears for the Remove beside a clock rule. { $rule } is the rule in words.
window-phone-auto-remove-about = Verwijder de regel { $rule }

# The title of the question before a clock rule is removed.
window-phone-auto-remove-title = Deze regel verwijderen?

# The question before a clock rule is removed. { $rule } is the rule in words.
window-phone-auto-remove-question = De regel { $rule } verwijderen? Dit kun je niet terugdraaien.

# What a screen reader hears for the Apply now beside a clock rule that did not run. { $rule } is the rule in words.
window-phone-clock-apply-about = Pas de regel { $rule } nu toe

# What a screen reader hears for the Got it beside a clock rule that did not run and is over. { $rule } is the rule in words.
window-phone-clock-dismiss-about = Begrepen, de regel { $rule } is voorbij

# The name over the form for a new clock rule on the phone, and the names of its two time fields. Short: they are labels.
window-phone-clock-new = nieuwe tijdregel

window-phone-clock-from = van

window-phone-clock-to = tot

# The line on the language page of the phone.
window-phone-language-hint = Kies de taal. Die gaat in als sonostune de volgende keer start. Om het opnieuw te starten sluit je de app (veeg hem weg bij je recente apps) en open je hem weer.

# The check page on the phone when the check did not finish.
window-phone-check-failed = De controle is niet afgerond. Ga terug en open Controleer mijn systeem opnieuw.

# The line over the report on the check page.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-check-hint = { $device ->
    [computer] Dit is wat er gekopieerd zou worden. Er verlaat niets deze computer totdat je "verslag kopiëren" kiest.
    [tablet] Dit is wat er gekopieerd zou worden. Er verlaat niets deze tablet totdat je "verslag kopiëren" kiest.
   *[phone] Dit is wat er gekopieerd zou worden. Er verlaat niets deze telefoon totdat je "verslag kopiëren" kiest.
  }

# The first line of the say something page on the phone: this plays out loud. { $room } is the name of the room.
window-phone-say-loud-here = Dit speelt hardop in { $room }.

# The same, when every room is picked.
window-phone-say-loud-everywhere = Dit speelt hardop in alle kamers.

# The line under it: what to type, and that the music comes back.
window-phone-say-hint = Typ wat de speaker moet zeggen. Er speelt niets totdat je op "zeg het" drukt. Daarna komt de muziek terug.

# The name over the choice between this room and every room. Short: it is a label.
window-phone-say-where = waar

# The say something page on a device that has no voice to read a message with.
# { $device } is the kind of device this runs on and picks the words: computer, tablet or phone. Keep those three keys exactly as they are and translate only the text after them. The line with * is the one used for any other value.
window-phone-say-no-voice = { $device ->
    [computer] Deze computer heeft geen stemprogramma dat sonostune kan gebruiken, dus "zeg het" blijft uit. Neem je bericht op als geluidsbestand en kies "speel een geluid af" om het af te spelen. Er wordt niets afgespeeld of veranderd totdat je dat doet.
    [tablet] Deze tablet heeft geen stem om een bericht mee voor te lezen. Installeer een tekst-naar-spraak-app uit je appwinkel (Spraakservices van Google is een bekende), dan werkt deze pagina. Hier speelt of verandert niets.
   *[phone] Deze telefoon heeft geen stem om een bericht mee voor te lezen. Installeer een tekst-naar-spraak-app uit je appwinkel (Spraakservices van Google is een bekende), dan werkt deze pagina. Hier speelt of verandert niets.
  }

# The seats page and the blind test page in the demo, which has no measurements and plays no test.
window-phone-demo-no-measuring = De demo heeft geen metingen en geen blinde test. Met een echte speaker staan ze hier.

# The question on the phone before a favourite replaces the queue. { $notice } is a whole sentence that says what is replaced. { $title } is the name of the favourite.
window-phone-replace-question = { $notice } { $title } nu afspelen?

# Said when the rule a person asked to remove is no longer in the list, or has changed since the question.
auto-rule-changed = Die regel staat niet meer in de lijst, of hij is veranderd, dus er is niets verwijderd. Kijk in de lijst en probeer het opnieuw.
# Said when a rule could not be added or removed, or the rules not switched on or off: another copy held the file.
auto-rules-busy = Er is niets veranderd, omdat een andere kopie van sonostune op dat moment de regels aanpaste. Wacht even en probeer het opnieuw.

# The check report on a phone. The same lines as the computer's report, said for a phone: no terminal, no Mac privacy setting, no firewall.
check-file-server-phone = Een bestand van deze telefoon afspelen is niet geprobeerd, want dat maakt geluid op de speaker.
check-control-no-phone = Neemt commando's aan: nee. Hij antwoordde niet. Controleer of hij aanstaat en op hetzelfde wifi-netwerk zit als deze telefoon en voer de controle opnieuw uit.
check-reach-yes-phone = Kan naar deze telefoon sturen: ja. Live-updates en meldingen komen door.
check-reach-no-phone = Kan naar deze telefoon sturen: nee. Een VPN, of een gastnetwerk dat apparaten van elkaar scheidt, blokkeert het misschien. Zet de VPN uit of ga naar je thuisnetwerk en voer de controle opnieuw uit.
check-reach-failed-phone = Kan naar deze telefoon sturen: we konden het niet controleren. Voer de controle opnieuw uit.
check-reach-not-checked-phone = Kan naar deze telefoon sturen: niet gecontroleerd, omdat hij geen commando's aanneemt.
# { $count } is how many network connections of this phone we asked from. { $sources } is their addresses with the last part hidden. Keep the keys one and other.
check-tried-sources-phone = { $count ->
    [one] We vroegen vanaf { $count } netwerkverbinding van deze telefoon: { $sources }.
   *[other] We vroegen vanaf { $count } netwerkverbindingen van deze telefoon: { $sources }.
  }
check-tried-sources-unknown-phone = We konden de lijst met netwerkverbindingen van deze telefoon niet lezen, dus we vroegen vanaf degene die het systeem koos.
check-tried-failed-phone = Het zoeken kon niet beginnen op deze telefoon. Controleer of sonostune het netwerk mag gebruiken en voer de controle opnieuw uit.
check-vpn-phone = Er staat misschien een VPN aan. Een VPN houdt deze telefoon gescheiden van de speakers. Zet hem uit en voer de controle opnieuw uit.
check-hint-network-phone = { "  * " }Zit deze telefoon op hetzelfde wifinetwerk als de speaker? Mobiele data kan er niet bij, en een gastnetwerk of een VPN houdt ze uit elkaar.
check-hint-address-phone = { "  * " }Of geef het adres van de speaker, bijvoorbeeld 192.168.1.20. De Sonos-app toont het onder Instellingen > Systeem > Over mijn systeem. Kies in sonostune "terug" en typ het adres in het vak onder het probleem.

# The line at the top of the favourites page of the phone. { $room } is the room's name. A radio station plays at once and changes no queue; a playlist or an album replaces the queue, and asks first when the queue has songs.
window-phone-favourites-intro = Afspelen start een favoriet meteen in { $room }. Een afspeellijst of een album vervangt de wachtrij, en vraagt eerst als er nummers in de wachtrij staan. Wachtrij opent hierna afspelen en aan de wachtrij toevoegen, die laten wat er speelt met rust.
# The heading over the Sonos playlists on the favourites page. Sonos is a name: keep it.
window-section-playlists = Sonos-afspeellijsten
# Shown when the Sonos playlists can't be read but the favourites can.
# { $button } is the name of the button that reads the list again, in the words of the page (window-phone-favourites-reload).
window-playlists-cant-read = kan de Sonos-afspeellijsten nu niet lezen. Kies '{ $button }' om het opnieuw te proberen.
# A quiet line under the favourites while the Sonos playlists are read for the first time.
window-playlists-reading = de Sonos-afspeellijsten worden gelezen

# The line at the top of More, under the sentence that the speaker can't be reached, while it can't be. The rows that need the speaker are dimmed until it is back.
window-phone-more-lost = De grijze onderdelen werken weer zodra de speaker terug is.

# The line of a running blind test on the phone. { $round } is the round, { $rounds } how many there are.
window-phone-blind-round = Ronde { $round } van { $rounds }. Druk op A of B om het te horen en kies daarna wat je mooier vindt.

# The button on the favourites page of the phone that reads the list from the speaker again.
window-phone-favourites-reload = Lees de lijst opnieuw

## Het geluid uit- en aanzetten

mute-done-on = Het geluid is uit.
mute-done-off = Het geluid staat weer aan.
# { $rooms } lists the rooms of the group, for example "Kitchen, Den and Living".
mute-group-on = Het geluid is uit in elke kamer van de groep ({ $rooms }).
# { $rooms } lists the rooms of the group, for example "Kitchen, Den and Living".
mute-group-off = Het geluid staat weer aan in elke kamer van de groep ({ $rooms }).
# { $why } is the reason from the speaker.
mute-failed-on = Het geluid uitzetten lukte niet ({ $why }). Controleer of de speaker aan staat en op je netwerk zit en probeer het opnieuw.
# { $why } is the reason from the speaker.
mute-failed-off = Het geluid weer aanzetten lukte niet ({ $why }). Controleer of de speaker aan staat en op je netwerk zit en probeer het opnieuw. Lukt het nog steeds niet, gebruik dan de Sonos-app.
# The name a screen reader says for the muted word, which is a button that turns the sound back on.
window-unmute-name = Zet het geluid weer aan
# The same, for a room that plays in a group: the button turns the sound on in every room of the group.
window-unmute-name-group = Zet het geluid weer aan in alle kamers van de groep

# --- shuffle, repeat, crossfade and mute in the player
# The name of the shuffle button in the player.
window-shuffle = shuffle
# The tip on the shuffle button, which a screen reader also says. { $state } is a key the program picks: is-on or is-off. Keep the keys.
window-shuffle-tip = { $state ->
    [is-on] Shuffle staat aan. Druk om het uit te zetten.
   *[is-off] Shuffle staat uit. Druk om het aan te zetten.
  }
# The name of the repeat button in the player.
window-repeat = herhalen
# The tip on the repeat button, which a screen reader also says. { $repeat } is a key the program picks: off, all or one. Keep the keys.
window-repeat-tip = { $repeat ->
    [off] Herhalen staat uit. Druk om de hele wachtrij te herhalen.
    [all] Herhalen staat aan voor de hele wachtrij. Druk om dit nummer te herhalen.
   *[one] Herhalen staat aan voor dit nummer. Druk om herhalen uit te zetten.
  }
# The tip on a shuffle or repeat button that can't be pressed, because the speaker is in a play mode sonostune does not know.
window-modes-odd = De speaker staat in een afspeelstand die sonostune met rust laat. Verander shuffle en herhalen in de Sonos-app.
# The name of the crossfade switch above the queue.
window-crossfade = crossfade
# The tip on the crossfade switch.
window-crossfade-tip = Laat een nummer overlopen in het volgende.
# The name a screen reader says for the button next to the volume that turns the sound off.
window-mute-name = Zet het geluid uit
# The same, for a room that plays in a group: the button turns the sound off in every room of the group.
window-mute-name-group = Zet het geluid uit in alle kamers van de groep
# The name a screen reader says for the same button while the room is muted: it says where things are and what a press does.
window-mute-button-on = Het geluid staat uit. Druk om het aan te zetten.
# The same, for a room that plays in a group.
window-mute-button-on-group = Het geluid staat uit in alle kamers van de groep. Druk om het aan te zetten.

# --- the menu after a long press in a text box on a phone
window-text-cut = Knippen
window-text-copy = Kopiëren
window-text-paste = Plakken
window-text-select-all = Alles selecteren

# --- when the phone's clipboard would not take a copy, or has no text to paste
# Shown in the menu of a text box after Copy or Cut did not reach the phone's clipboard. The text stays in the box.
window-text-not-copied = Kopiëren is niet gelukt. Er is niets geknipt. Probeer het nog eens.
# Shown in the menu of a text box after Paste when the clipboard holds no text (it is empty, or holds a picture or a file).
window-text-no-paste = Er staat geen tekst op het klembord om te plakken.
# Shown under the copy button of the system check when the phone's clipboard would not take the report.
window-check-not-copied = Het verslag kon niet worden gekopieerd. Tik op "verslag kopiëren" om het nog eens te proberen.
# { $name } is the name of a profile. Shown when the phone's clipboard would not take the shared profile.
window-share-not-copied = '{ $name }' kopiëren is niet gelukt. Tik op de deelknop ervan om het nog eens te proberen.

# De namen van de tabbladen van het computervenster. Kort: ze staan in één rij.
window-tab-sound = Geluid
window-tab-queue = Wachtrij
window-tab-favourites = Favorieten
window-tab-alarms = Wekkers
window-tab-sleep = Slaap
window-tab-automatic = Automatisch
window-tab-rooms = Kamers
window-tab-more = Meer
# De knop aan het eind van de rij tabbladen als ze niet allemaal passen. Hij opent een menu met de tabbladen die niet pasten.
window-tabs-more = Meer tabbladen
# Het menu dat opent onder de naam van de kamer in de speler van het computervenster.
window-room-menu-switch = Andere kamer kiezen
window-room-menu-rooms = Kamers en groepen
window-room-menu-pause = Overal pauzeren
window-room-menu-resume = Hervat wat ik op pauze zette
# Het kleine label boven de profielknoppen in de speler van het computervenster. Wordt in hoofdletters getoond.
window-profile-label = profiel

## Backup and restore on the phone (#280)

# The name of the backup page, and of its row in More. Short: it is a label.
window-phone-backup = back-up

# The hover text of its row in More.
window-phone-backup-tip = Bewaar een back-up van de instellingen van je speakers, of zet er een terug.

# The first lines of the backup page: what a backup is, and that it works on the computer too.
window-phone-backup-intro = Een back-up is één bestand met de instellingen van elke kamer, je profielen, wekkers, vastgezette kamers, automatische regels en scenes. Jij kiest waar het naartoe gaat. Een back-up van hier werkt ook op de computer, en andersom.

# The button that saves a backup. Short: it is a label.
window-phone-backup-save = bewaar een back-up

# Under that button.
window-phone-backup-save-note = Opent de bestandskiezer van je telefoon, waar je de map kiest. Er verandert niets aan een speaker. Gebruik voor elke back-up een nieuwe naam: opslaan over een ouder bestand kan het kwijtmaken als de telefoon halverwege stopt.

# The button that puts a backup back. Short: it is a label.
window-phone-backup-open = zet een back-up terug

# Under that button.
window-phone-backup-open-note = Opent de bestandskiezer om een back-up te kiezen. Je ziet eerst wat er zou veranderen, en er verandert niets voordat je ja zegt.

# Said while the rooms are read for a backup, before the file picker opens.
window-phone-backup-making = De kamers worden gelezen voor de back-up. Daarna opent de bestandskiezer.

# Said while the file picker to save is open.
window-phone-backup-waiting-save = Wacht tot je een plek voor het bestand kiest. Er wordt niets bewaard totdat je dat doet.

# Said while the file picker to choose a backup is open.
window-phone-backup-waiting-open = Wacht tot je een bestand kiest. Er verandert niets totdat je ja zegt.

# Said while the chosen file and the rooms are read, before the question.
window-phone-backup-reading = Het bestand en de kamers worden gelezen. Er verandert nog niets.

phone-backup-saved = Bewaard: { $rooms ->
    [one] { $rooms } kamer
   *[other] { $rooms } kamers
  }, { $profiles ->
    [one] { $profiles } profiel
   *[other] { $profiles } profielen
  } en { $alarms ->
    [one] { $alarms } wekker
   *[other] { $alarms } wekkers
  }. Zet hem terug vanaf deze pagina of vanaf de computer.

# Said while the backup is being put back.
window-phone-backup-working = De back-up wordt teruggezet. Even geduld en laat de app open.

# Over the list of what putting the backup back would change.
window-phone-backup-ask = Dit verandert er als je de back-up terugzet. Er is nog niets veranderd.
# Under the box with what putting the backup back would change, when the list is longer than the box (phone and computer).
window-backup-list-longer = De lijst is langer dan dit vak. Scrol erin om elke wijziging te zien.

# The answer yes under that list. Short: it is a label.
window-phone-backup-yes = zet terug

# The answer no under that list. Short: it is a label.
window-phone-backup-no = annuleer

# Said when the file picker could not be opened. Nothing was saved or changed.
phone-backup-no-picker = Deze telefoon heeft geen bestandskiezer die sonostune kan openen, dus er is niets bewaard of veranderd. Controleer of de Bestanden-app van de telefoon aanstaat en probeer het opnieuw.

# Said when the person left the file picker to save without choosing a place.
phone-backup-not-saved = Er is niets bewaard. Kies "bewaar een back-up" om het opnieuw te proberen.

# Said when the person left the file picker to choose a backup without choosing.
phone-backup-not-changed = Er is niets veranderd.

# Said when a backup could not be written whole and nothing is left: a new file made for it was deleted again.
phone-backup-save-failed = De back-up is niet bewaard en er is niets achtergebleven. Kies een andere plek of maak ruimte vrij op de telefoon en probeer het opnieuw.

# Said when a backup could not be written into a file that already held something, and that file is as it was.
phone-backup-save-kept = De back-up is niet bewaard. Het bestand dat je koos is zoals het was. Kies een andere naam of maak ruimte vrij op de telefoon en probeer het opnieuw.

# Said when a backup could not be written into a file that already held something, and that file could not be put back whole.
phone-backup-save-damaged = De back-up is niet bewaard en het bestand dat je koos is misschien beschadigd. Er stond eerder iets in: controleer het voor je het gebruikt en bewaar onder een andere naam.

# Said when the file the person picked already holds something that is too big, or could not be read, so nothing was written to it.
phone-backup-save-refused = Er is niets bewaard en er is geen speaker veranderd. Je kunt de plek of het bestand dat je koos niet veilig gebruiken, bijvoorbeeld omdat er al iets in staat dat te groot is of niet gelezen kon worden. Er kan daar een nieuw, leeg bestand zijn gemaakt: verwijder het als je het ziet. Kies een andere naam of een andere plek.

# Said when a backup could not be written and a new, empty or half written file could not be deleted.
phone-backup-save-left-over = De back-up is niet bewaard. Er staat misschien een leeg of half geschreven bestand op de plek die je koos. Verwijder het als je het ziet en probeer het opnieuw.

# Said when the place the person picked took too long to answer while the backup was written.
phone-backup-save-timed-out = De plek die je koos antwoordde te traag, dus de back-up is niet bewaard. Een bestand daar kan leeg of beschadigd zijn. Controleer het voor je het gebruikt of kies een andere plek.

# Said when the chosen file could not be read.
phone-backup-unreadable = De telefoon kon dat bestand niet lezen. Kies het opnieuw of kies een ander bestand.

# Said when the phone could not say where the file picker request stands. Nothing is known about a save, so the person is told to look.
phone-backup-no-answer = De telefoon zei niet hoe het ging. Er is geen speaker veranderd. Als je aan het bewaren was, kijk dan op de plek die je koos: daar kan een bestand ontbreken of leeg zijn. Probeer het daarna opnieuw.

# Said when the file picker answered after the app had been ended and started again: the phone's answer has nothing to go with.
phone-backup-lost = De app werd gesloten terwijl de bestandskiezer open stond, dus er is niets bewaard en er is niets veranderd. Begin opnieuw.

# Said when the chosen file is empty.
phone-backup-empty = Dat bestand is leeg, dus het is geen back-up. Kies de back-up die je hebt bewaard of bewaar een nieuwe.

# Said when the chosen file is not a backup of ours.
phone-backup-not-ours = Dat bestand is geen sonostune-back-up. Kies het bestand dat je met "bewaar een back-up" hebt bewaard, of bewaar een nieuwe.

# Said when the person left the page or the app while the question was open, so the question went away.
window-phone-backup-left = Je bent weggegaan voordat je ja zei, dus er is niets veranderd. Kies het bestand opnieuw.

# --- the small remote in the menu bar and the tray (sonostune tray)

# The line under the room's name in the icon's menu when nothing plays.
tray-nothing = Er speelt niets

# The same, when the room plays the sound of the TV.
tray-tv = Het tv-geluid speelt

# The same, for music that has no title. { $source } is the kind of source, such as radio or an internet stream.
tray-source = Er speelt: { $source }

# The line under the room's name when the song is paused. { $title } is the song.
tray-track-paused = Gepauzeerd: { $title }

# The line under the song's title: who made it. { $artist } is the artist.
tray-track-artist = van { $artist }

# The menu item that starts the music again.
tray-play = Afspelen

# The menu item that pauses the music.
tray-pause = Pauzeren

# The menu line that shows how loud it is. { $volume } is a number from 0 to 100.
tray-volume = Volume: { $volume }

# The menu line shown instead of the volume buttons when the room's volume is fixed.
tray-volume-fixed = Het volume van deze kamer staat vast.

# The second menu line under the fixed volume line: why there are no buttons.
tray-volume-fixed-why = Je kunt het hier niet veranderen.

# The menu item that raises the volume a little.
tray-louder = Harder

# The menu item that lowers the volume a little.
tray-softer = Zachter

# The volume list in the icon's menu: the level the room is at now, shown but not clickable. { $level } is a number from 0 to 100.
tray-level-current = { $level } (nu)

# The menu part that lists the profiles to apply.
tray-profiles = Profielen

# The menu part that lists the rooms, shown only when there is more than one.
tray-rooms = Kamer om te bedienen

# A room in that list that is the one controlled now. { $room } is the room's name.
tray-room-current = { $room } (in gebruik)

# The menu item that opens the big sonostune window.
tray-open = Open het venster

# The menu item that removes the icon. The music and the rules carry on.
tray-quit = Sluit dit icoon

# The first line of the menu after a click that failed. { $why } says what went wrong, as a sentence.
tray-failed = Dat is niet gelukt: { $why }

# The menu line shown while the first look for a speaker runs.
tray-looking = Je speaker wordt gezocht

# The menu line over the rooms when there are several and none was chosen yet.
tray-pick = Kies een kamer om te bedienen

# The menu line when the room does not answer. { $room } is the room's name.
tray-silent = { $room } antwoordt niet.

# Menu line under a room that does not answer, and under "no speaker found": what to check.
tray-check = Controleer of hij aanstaat en op dit netwerk zit.

# Menu line under a room that does not answer: that it is tried again without a click.
tray-tries-again = Dit probeert het vanzelf opnieuw.

# The menu line when no speaker was found at all.
tray-no-room = Geen speaker gevonden.

# Menu line under "no speaker found": that the search is repeated without a click.
tray-looks-again = Dit zoekt vanzelf opnieuw.

# Said when a room picked from the menu is not known any more.
tray-room-gone = Die kamer staat niet meer in je lijst. Open het venster om je kamers opnieuw te zoeken.

# Said in the menu when the button that opens the window could not start it. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
tray-window-failed = Het venster is niet gestart ({ $why }). Start het zelf met: { $command }

# Menu line, for a while, when "Open the window" is clicked and a window is open already.
tray-window-open = Het venster is al open. Zoek het op je scherm.

# Printed when a second icon was asked for. Only one runs at a time.
tray-already-running = Het icoon staat al aan. Zoek het in de menubalk of het systeemvak.

# Printed on Linux when nothing on the desktop can show a tray icon. { $command } is a command to type: keep it exactly as it is.
tray-no-tray = Je bureaublad toont geen icoontjes in het systeemvak. Installeer op GNOME de AppIndicator-extensie ("AppIndicator and KStatusNotifierItem Support"), meld je af en weer aan, en typ dan { $command } opnieuw.

# Printed when the icon could not start. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
tray-cant-show = Het icoon kon niet worden getoond ({ $why }). Controleer of je bent aangemeld op een bureaublad, en typ dan { $command } opnieuw.

# Said after the small remote was set to start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-on-done = De kleine afstandsbediening start voortaan elke keer dat je je aanmeldt. Nu start hij niet. Typ dit om hem nu te starten: { $command }

# Said when the small remote was set to start at sign-in already.
tray-login-on-already = De kleine afstandsbediening start al als je je aanmeldt, dus er is niets veranderd.

# Said when the sign-in item of the small remote pointed to another copy of sonostune and now points to this one.
tray-login-on-moved = Het aanmeld-item van de kleine afstandsbediening wees naar een andere kopie van sonostune (de app is misschien verplaatst). Het start nu deze.

# Said when the sign-in item of the small remote was there but switched off in the desktop's list of startup programs (Linux only), and is switched on again.
tray-login-on-repaired = Het aanmeld-item van de kleine afstandsbediening was er, maar je desktop had het uitgezet in de lijst met opstartprogramma's. Het staat weer aan.

# Said after the small remote was set not to start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-off-done = De kleine afstandsbediening start niet meer bij het aanmelden. Een icoon dat nu aan staat, blijft staan tot je het sluit. Typ dit om het weer aan te zetten: { $command }

# Said when the small remote did not start at sign-in already.
tray-login-off-none = De kleine afstandsbediening startte niet bij het aanmelden, dus er is niets veranderd.

# Added when sonostune is in a place that can go away. { $command } is a command to type: keep it exactly as it is.
tray-login-unsteady = Let op: sonostune staat op een plek die kan verdwijnen (een schijfkopie, de map Downloads of de map waarin het gebouwd is). Zet het ergens blijvend neer, bijvoorbeeld in de map Programma's, en typ dan { $command } opnieuw.

# What `tray login` says when the small remote does not start at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-status-off = De kleine afstandsbediening start niet als je je aanmeldt. Typ dit om dat wel te laten gebeuren: { $command }

# What `tray login` says when the small remote starts at sign-in. { $command } is a command to type: keep it exactly as it is.
tray-login-status-on = De kleine afstandsbediening start als je je aanmeldt. Typ dit om dat te stoppen: { $command }

# What `tray login` says when the sign-in item starts another copy of sonostune. { $command } is a command to type: keep it exactly as it is.
tray-login-status-moved = De kleine afstandsbediening start bij het aanmelden, maar vanuit een andere kopie van sonostune (de app is misschien verplaatst). Typ dit om deze kopie te laten starten: { $command }

# What `tray login` says when the sign-in item is there but switched off in the desktop's list of startup programs (Linux only). { $command } is a command to type: keep it exactly as it is.
tray-login-status-idle = Het aanmeld-item van de kleine afstandsbediening is er, maar je desktop heeft het uitgezet in de lijst met opstartprogramma's. Typ dit om het aan te zetten: { $command }

# Printed to the terminal when the Mac could not be told to open the window when sonostune is opened from the Dock or Finder. The icon goes on without it.
tray-reopen-failed = Sonostune openen via het Dock of Finder opent het venster niet zolang alleen het icoon draait.

# The small remote's menu: the line with a tick that switches the keyboard's media keys (play, pause, next, previous) on or off.
tray-keys = Mediatoetsen

# The small remote's menu: pauses every room that plays, whichever room the icon controls. Shown when more than one room is known.
tray-pause-everywhere = Overal pauzeren

# The small remote's menu: starts again the rooms "pause everywhere" paused. Shown while some wait for it.
tray-resume-everywhere = Hervat wat ik op pauze zette

# The small remote's menu, under the media keys line when the system would not give them to us. { $why } is the system's reason.
media-keys-refused = De mediatoetsen kunnen niet worden gebruikt. Het icoon werkt verder gewoon, alleen zonder de toetsen. Zet de mediatoetsen uit en weer aan om het opnieuw te proberen. Het systeem zegt: { $why }

# The reason shown when the system gave no reason of its own.
media-keys-no-reason = Je systeem zei niet waarom.

# The reason shown when the place for the media keys closed after it was taken, or another program took its name (Linux).
media-keys-gone = Je computer heeft de plek voor de mediatoetsen gesloten, of een ander programma heeft die overgenomen. De maker heeft dit nog niet op Linux getest.

# The reason shown when there is no session bus, which Linux needs for the media keys (a plain SSH login has none).
media-keys-no-bus = De mediatoetsen werken alleen als je bent ingelogd op het bureaublad van deze computer zelf. Inloggen vanaf een andere computer werkt niet. Log in op het bureaublad en probeer het opnieuw. De maker heeft dit nog niet op Linux getest.

# What the system's "now playing" place shows on the line under the title, when the track has no album. { $room } is the name of the room that plays.
media-keys-room = Speelt in { $room }

# What the system's "now playing" place shows on the line under the title. { $album } is the album, { $room } the name of the room that plays.
media-keys-album-room = { $album } in { $room }

# Said after `sonostune tray keys on` and by the window's switch. { $command } is a command to type: keep it exactly as it is.
media-keys-on-done = De mediatoetsen staan aan. Zolang de kleine afstandsbediening draait, bedienen de toetsen voor afspelen, pauzeren, volgende en vorige op je toetsenbord je Sonos-kamer. sonostune houdt dan de plek vast waar je computer laat zien wat er speelt, dus deze toetsen komen misschien niet meer aan bij de muziekspeler die je eerder gebruikte (Spotify of Muziek, bijvoorbeeld) totdat je dit uitzet. Om het uit te zetten, typ je: { $command }

# Said after `sonostune tray keys on` when it was on already.
media-keys-on-already = De mediatoetsen stonden al aan, dus er is niets veranderd.

# Said after `sonostune tray keys off` and by the window's switch. { $command } is a command to type: keep it exactly as it is.
media-keys-off-done = De mediatoetsen staan uit. Een kleine afstandsbediening die draait geeft de plek zo meteen terug, zodat een andere speler de toetsen weer kan gebruiken. Om ze weer aan te zetten, typ je: { $command }

# Said after `sonostune tray keys off` when it was off already.
media-keys-off-none = De mediatoetsen stonden al uit, dus er is niets veranderd.

# What `sonostune tray keys` says when the media keys are on. { $command } is a command to type: keep it exactly as it is.
media-keys-status-on = De mediatoetsen staan aan. Zolang de kleine afstandsbediening draait, bedienen de toetsen voor afspelen, pauzeren, volgende en vorige je Sonos-kamer. Om ze uit te zetten, typ je: { $command }

# What `sonostune tray keys` says when the media keys are off. { $command } is a command to type: keep it exactly as it is.
media-keys-status-off = De mediatoetsen staan uit. Om ze aan te zetten, typ je: { $command }

# Added to the status when the media keys are on but the small remote does not run. { $command } is a command to type: keep it exactly as it is.
media-keys-icon-off = De kleine afstandsbediening draait niet, dus de toetsen doen nog niets. Om hem te starten, typ je: { $command }

# Said in the window after the media keys switch is turned on. { $switch } is the name of that switch.
media-keys-on-done-window = De mediatoetsen staan aan. Zolang de kleine afstandsbediening draait, bedienen de toetsen voor afspelen, pauzeren, volgende en vorige op je toetsenbord je Sonos-kamer. sonostune houdt dan de plek vast waar je computer laat zien wat er speelt, dus deze toetsen komen misschien niet meer aan bij de muziekspeler die je eerder gebruikte (Spotify of Muziek, bijvoorbeeld) totdat je dit uitzet. Om het uit te zetten, gebruik je de schakelaar '{ $switch }'.

# Said in the window after the media keys switch is turned off. { $switch } is the name of that switch.
media-keys-off-done-window = De mediatoetsen staan uit. Een kleine afstandsbediening die draait geeft de plek zo meteen terug, zodat een andere speler de toetsen weer kan gebruiken. Om ze weer aan te zetten, gebruik je de schakelaar '{ $switch }'.

# Said in the window after the media keys are switched on when the small remote does not run. { $button } is the name of the button that starts it.
media-keys-icon-off-window = De kleine afstandsbediening draait niet, dus de toetsen doen nog niets. Om hem te starten, druk je op { $button }.

# Window, More tab: the switch for the keyboard's media keys, under the small remote's button.
window-more-keys = Gebruik de mediatoetsen met de kleine afstandsbediening

# Window, More tab: under that switch.
window-more-keys-about = De toetsen voor afspelen, pauzeren, volgende en vorige op je toetsenbord bedienen dan je Sonos-kamer, zolang de kleine afstandsbediening draait. sonostune houdt de plek vast waar je computer laat zien wat er speelt, dus deze toetsen komen ondertussen misschien niet meer aan bij de muziekspeler die je eerder gebruikte (Spotify of Muziek, bijvoorbeeld). Staat uit totdat je het aanzet.

# Window, More tab: the name over the button that starts the small remote.
window-more-remote = Kleine afstandsbediening

# Window, More tab: one sentence under that name.
window-more-remote-about = Een klein icoon in de menubalk of het systeemvak dat laat zien wat er speelt en afspelen, pauzeren, volume en je profielen heeft, ook als dit venster dicht is.

# Window, More tab: the button that starts the small remote.
window-more-remote-start = Start de kleine afstandsbediening

# Said in the window after the button was pressed.
window-more-remote-started = De kleine afstandsbediening staat aan. Zoek het icoon in de menubalk of het systeemvak.

# Window, More tab, on Windows only: said when the icon shows. Windows may put it behind the little arrow in the tray.
window-more-remote-started-windows = De kleine afstandsbediening staat aan. Op Windows kan het icoon achter het pijltje in het systeemvak zitten. Sleep het naar de balk om het in beeld te houden.

# Said in the window when the small remote was on already.
window-more-remote-already = De kleine afstandsbediening staat al aan. Zoek het icoon in de menubalk of het systeemvak.

# Said in the window when it could not start the small remote. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
window-more-remote-failed = De kleine afstandsbediening is niet gestart ({ $why }). Start hem zelf met: { $command }

# Window, More tab: said at once when the button is pressed, while the icon starts.
window-more-remote-starting = De kleine afstandsbediening wordt gestart. Het icoon verschijnt zo.

# Window, More tab: said when this desktop shows no tray icons. The button is the one on this page.
window-more-remote-no-tray = Je bureaublad toont geen icoontjes in het systeemvak. Installeer op GNOME de AppIndicator-extensie ("AppIndicator and KStatusNotifierItem Support"), meld je af en weer aan en druk dan opnieuw op de knop.

# Window, More tab: said when the icon program ended before the icon showed. { $command } is a command to type: keep it exactly as it is.
window-more-remote-ended = De kleine afstandsbediening sloot weer af voordat het icoon verscheen. Typ dit in een terminal om te zien waarom: { $command }

# Window, More tab: said when the icon program runs but its icon did not show in a few seconds.
window-more-remote-slow = De kleine afstandsbediening draait, maar het icoon is nog niet verschenen. Wacht even en kijk in de menubalk of het systeemvak. Blijft het weg, druk dan opnieuw op de knop.

# Window, More tab: the switch that makes the small remote start when the person signs in.
window-more-login = Start de kleine afstandsbediening als ik me aanmeld

# Window, More tab: under the switch when the sign-in item starts another copy of sonostune.
window-more-login-moved = Het aanmeld-item start sonostune vanaf een andere plek. De app is misschien verplaatst. Druk op Herstel om deze kopie te laten starten.

# Window, More tab: under the switch when the sign-in item is there but switched off in the desktop's list of startup programs (Linux only).
window-more-login-idle = Het aanmeld-item is er, maar je desktop heeft het uitgezet in de lijst met opstartprogramma's. Druk op Herstel om het aan te zetten.

# Window, More tab: the button that makes a sign-in item that is not right work again.
window-more-login-repair = Herstel

# Window, More tab: said after the switch for starting the small remote at sign-in was turned on. { $button } is the name of the button that starts it: keep it as the window shows it.
window-more-login-on-done = De kleine afstandsbediening start voortaan elke keer dat je je aanmeldt. Nu start hij niet. Druk op { $button } om hem nu te starten.

# Window, More tab: said after the switch for starting the small remote at sign-in was turned off.
window-more-login-off-done = De kleine afstandsbediening start niet meer bij het aanmelden. Een icoon dat nu aan staat, blijft staan tot je het sluit.

# Window, More tab: added when sonostune is in a place that can go away.
window-more-login-unsteady = Let op: sonostune staat op een plek die kan verdwijnen (een schijfkopie, de map Downloads of de map waarin het gebouwd is). Zet het ergens blijvend neer, bijvoorbeeld in de map Programma's, en zet deze schakelaar dan uit en weer aan.

# Window, More tab: under the switch when the window could not look at the sign-in item. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
window-more-login-unknown = Het venster kon niet nagaan of de kleine afstandsbediening bij het aanmelden start ({ $why }). Typ dit om het zelf te controleren: { $command }

# Said when sonostune cannot start another copy of itself. { $why } is the reason.
launch-cant-find-program = sonostune kon zijn eigen programmabestand niet vinden ({ $why }). Start het zelf vanuit een terminal.

# The same, when the start itself failed. { $why } is the reason.
launch-cant-start = sonostune kon het niet starten ({ $why }). Start het zelf vanuit een terminal.

# The battery of a portable speaker (a Move or a Roam). { $percent } is a number from 0 to 100. { $power } is a fixed key: charging, on-battery or unknown. Keep the keys.
battery-level = { $power ->
    [charging] { $percent } procent, aan het opladen
    [on-battery] { $percent } procent, niet aan het opladen
   *[unknown] { $percent } procent
  }

# What is shown for the battery of a portable speaker that did not answer this time. It is not a fault: a Move that sleeps often does not answer.
battery-unknown = nu niet bekend

# A line in the check report about one speaker. { $percent } is a number from 0 to 100.
check-battery-low = Batterij: { $percent } procent en de speaker laadt niet op. Laad hem snel op.

# Added to a room in the list of rooms when it has a battery. { $words } is a whole message about the battery, such as "64 percent, charging".
cli-room-battery = batterij: { $words }

# A label on the card of a room with a battery (a Move or a Roam). { $words } is a whole message about the battery, such as "64 percent, charging".
window-battery = batterij: { $words }

# Het label op de kaart van een kamer met een lege batterij die niet oplaadt. { $words } is een hele zin over de batterij.
window-battery-low = batterij bijna leeg: { $words }

# What the pointer rests on when the battery is low and the speaker is not charging.
window-battery-low-tip = De batterij is bijna leeg en de speaker laadt niet op. Laad hem snel op.

# { $text } is what was typed after --length.
alarm-length-unreadable = Kon "{ $text }" niet lezen als een duur. Gebruik iets als 30m, 1h of 1h30m.

# Said for a length of zero after --length.
alarm-length-zero = Een wekker moet minstens een minuut afgaan. Gebruik iets als 30m of 1h.

# Said for a length of a whole day or more after --length.
alarm-length-long = Een wekker kan korter dan een dag afgaan. Gebruik iets als 30m of 1h.

# { $text } is what was typed after alarm snooze.
alarm-snooze-unreadable = Kon "{ $text }" niet lezen als sluimertijd. Gebruik iets als 10m, van 1 minuut tot 1 uur.

# Said for a snooze that is zero or longer than an hour.
alarm-snooze-range = Sluimeren kan van 1 minuut tot 1 uur duren. Gebruik iets als 10m.

# Said when alarm edit names nothing to change. The example is a command: keep it as it is.
alarm-edit-nothing = Zeg wat er moet veranderen: een nieuwe tijd, of --days, --volume, --play, --chime, --length, --soft of --with. Bijvoorbeeld: sonostune alarm edit 14 07:45

# Said when an alarm was removed while a person was changing it.
alarm-edit-gone = Deze wekker is weg: hij is verwijderd terwijl je hem aanpaste. Er is niets opgeslagen. Kijk in de lijst en maak hem opnieuw aan als je hem nog wilt.

# Said when an alarm was changed somewhere else (in the Sonos app, say) while a person was changing it.
alarm-edit-changed = Deze wekker is ergens anders aangepast, bijvoorbeeld in de Sonos-app, terwijl je hem aanpaste. Er is niets opgeslagen, zodat die aanpassing niet verloren gaat. Bekijk de wekker zoals hij nu is en pas hem dan opnieuw aan.

# { $id } is the number of an alarm. { $summary } says when and what it plays now.
alarm-edit-edited = Wekker { $id } aangepast: { $summary }.

# { $id } is the number of an alarm.
alarm-edit-same = Wekker { $id } is al zo. Er is niets veranderd.

# Said after a change to an alarm that is switched off. { $command } is a command, shown as it is.
alarm-edit-is-off = De wekker staat uit, dus hij gaat niet af. Zet hem aan met: { $command }

# The same, said in the window.
alarm-edit-is-off-window = De wekker staat uit, dus hij gaat niet af. Zet hem aan in de lijst.

# { $level } is the volume the alarm rings at now.
alarm-edit-not-soft = De wekker begint niet meer zacht. Hij gaat af op volume { $level }.

# { $room } is the room the alarm is in. { $command } is a command, shown as it is.
alarm-edit-from-its-room = Een zachte start en andere kamers horen bij de kamer van de wekker, { $room }. Doe deze aanpassing voor die kamer: { $command }

# { $id } is the number of an alarm.
alarm-edit-move-linked = Wekker { $id } begint zacht of gaat ook af in andere kamers, en dat hoort bij zijn kamer, dus hij kan niet verhuisd worden. Verwijder hem en maak hem opnieuw aan in de andere kamer.

# { $id } is the number of an alarm. { $rooms } are the rooms that ring with it. --no-with is an option: keep it as it is.
alarm-edit-with-once = Wekker { $id } gaat ook af in { $rooms }, en een wekker die één keer afgaat, of op dagen die we niet kunnen lezen, kan geen andere kamers meenemen. Kies dagen die zich herhalen, of voeg --no-with toe zodat hij alleen in deze kamer afgaat.

# Said when a soft start is asked for on an alarm whose volume can't be read. --volume is an option: keep it as it is.
alarm-edit-soft-needs-volume = Het volume van deze wekker is niet te lezen, dus sonostune weet niet waar een zachte start naartoe moet klimmen. Voeg --volume toe, bijvoorbeeld --volume 30.

# { $why } is the reason from the computer.
alarm-edit-soft-unreadable = Kon de zachte wekkers niet lezen ({ $why }), dus er is niets veranderd. Zorg dat sonostune zijn instellingenmap mag lezen en probeer het opnieuw.

# { $why } is the reason from the computer.
alarm-edit-rules-unreadable = Kon de regels niet lezen ({ $why }), dus er is niets veranderd: deze wekker gaat misschien ook af in andere kamers, en hun groepering zou op de oude tijd blijven staan. Zorg dat sonostune zijn instellingenmap mag lezen en probeer het opnieuw.

# { $why } is the reason from the computer.
alarm-edit-not-kept = Er is niets veranderd, omdat sonostune de zachte start of de groepering niet kon bewaren ({ $why }). Zorg dat sonostune naar zijn instellingenmap mag schrijven en probeer het opnieuw.

# Said when another sonostune held a list for too long.
alarm-edit-busy = Er is niets veranderd, omdat een ander exemplaar van sonostune net dezelfde lijst aanpaste. Wacht even en probeer het opnieuw.

# { $id } is the number of an alarm. { $command } is a command, shown as it is.
alarm-edit-unsure = De speaker antwoordde niet, dus we weten niet of hij de aanpassing van wekker { $id } heeft overgenomen. Kijk met: { $command } Doe daarna dezelfde aanpassing opnieuw: dat zet ook de zachte start en de andere kamers goed.

# { $id } is the number of an alarm. { $why } is the reason from the computer. { $command } is a command, shown as it is.
alarm-edit-out-of-step = De zachte start of de groepering van wekker { $id } kon niet worden teruggezet zoals hij was ({ $why }), dus ze kloppen misschien niet met de wekker. Doe dezelfde aanpassing opnieuw als de speaker antwoordt, dan komt het goed, of kijk met: { $command }

# Said when the speaker answers no to a snooze.
alarm-snooze-cant = De speaker zei nee tegen het sluimeren. Om de wekker stil te krijgen, zet je de speaker op pauze of voer je sonostune pause uit.

# { $room } is the room that was asked.
alarm-snooze-nothing = Er gaat nu in { $room } geen wekker af, dus er is niets om te laten sluimeren.

# { $id } is the number of an alarm. { $time } is when it rings. { $length } is how long the snooze lasts, like 10 min.
alarm-snooze-done = Wekker { $id } ({ $time }) sluimert { $length }.

# { $length } is how long the snooze lasts, like 10 min.
alarm-snooze-done-unknown = De wekker die afging sluimert { $length }.

# { $at } is a time on the speaker's own clock, like 07:19.
alarm-snooze-again = Hij gaat weer af om ongeveer { $at }, volgens de eigen klok van de speaker.

# { $start } is the volume a soft alarm starts at.
alarm-snooze-soft = Dit is een zachte wekker: hij komt misschien terug op zijn beginvolume, { $start }, en klimt niet opnieuw, want het klimmen volgt alleen op het eerste afgaan. Zet hem zelf harder als dat nodig is.

# { $rooms } are the rooms that ring with the alarm.
alarm-snooze-with = { $rooms } deden mee met deze wekker. Ze blijven erbij tot de tijd is verstreken die de wekker mag afgaan. Gaat hij na die tijd weer af, dan alleen in deze kamer.

# Window, Alarms: the button that opens the form to change an alarm.
window-alarm-edit = aanpassen

# Window, Alarms: what the edit button of an alarm does.
window-alarm-edit-tip = Pas de tijd, dagen, muziek of kamers van deze wekker aan.

# Window, Alarms: the heading of the form while an alarm is being changed. { $alarm } is its time and days.
window-alarm-editing = wekker van { $alarm } aanpassen

# Window, Alarms: the button that writes the changes to the alarm.
window-alarm-save = wijzigingen opslaan

# Window, Alarms: what the save button does.
window-alarm-save-tip = Past deze wekker aan op de speaker. Alles wat je niet veranderde blijft zoals het was.

# Window, Alarms: the button that closes the form without changing the alarm.
window-alarm-cancel = annuleren

# Window, Alarms: a choice that keeps what the alarm has now, in a menu of days or music. { $what } says what that is.
window-alarm-keep = zoals nu: { $what }

# Window, Alarms: said under the form when the alarm plays something that is not the chime or one of the favourites.
window-alarm-keep-note = Deze wekker speelt iets wat geen van je favorieten is. Het blijft zoals het is, tenzij je iets anders kiest.

# Window, Alarms: the button for the alarm that rings now. { $time } is how long, like 10 min.
window-alarm-snooze = sluimer { $time }

# Window, Alarms: what the snooze button does.
window-alarm-snooze-tip = Maakt de wekker die afgaat stil en laat hem na een tijdje weer afgaan.

# Window, Alarms: said for the alarm that rings now.
window-alarm-ringing = gaat nu af

# Window, Alarms: what a screen reader says for the edit button of an alarm. { $time } is the alarm's time.
window-alarm-edit-about = Pas de wekker van { $time } aan

# { $file } is a path. { $why } is a short reason, for example "it is too big", or the reason from the computer.
store-scenes-cant-read = kan { $file } niet lezen ({ $why }). Je scenes worden pas weer gebruikt als het bestand te lezen is. Verwijder dat bestand en sla de scenes opnieuw op.

# { $file } is a path. { $number } is a line number in it.
store-scenes-bad-line = Regel { $number } van { $file } is niet door sonostune geschreven, dus de scenes blijven zoals ze zijn. Herstel die regel, of verwijder het bestand en sla de scenes opnieuw op.

# { $file } is a path.
store-scenes-newer = { $file } is geschreven door een nieuwere sonostune, dus de scenes blijven zoals ze zijn. Werk sonostune bij om ze te gebruiken.

# Said when a scene's name can't be used. { $name } is what was typed. { $most } is the most characters a name may have.
scene-name-bad = '{ $name }' kan niet de naam van een scene zijn. Gebruik 1 tot { $most } tekens, bijvoorbeeld "Eten".

# { $most } is how many scenes can be kept. { $command } is a command to type: keep it exactly as it is.
scene-too-many = Er zijn al { $most } scenes. Verwijder er een die je niet gebruikt met { $command }.

# Said when the scenes would not fit in their file.
scene-too-big = De scenes passen niet in hun bestand. Verwijder er een die je niet gebruikt.

# { $most } is how many rooms a scene can hold.
scene-too-many-rooms = Een scene kan hooguit { $most } kamers bevatten.

# One room of a scene in a list. { $room } is a room name. { $level } is its volume.
scene-room-at = { $room } op { $level }

# One room of a scene in a list, when its volume is fixed. { $room } is a room name.
scene-room-fixed = { $room } (vast volume)

# What a scene holds. { $name } is the scene's name. { $count } is how many rooms it has. { $rooms } is a list of rooms with their volumes.
scene-describe = { $count ->
    [one] { $name }: { $rooms }.
   *[other] { $name }: { $rooms } spelen samen.
  }

# Said after what a scene holds. { $profile } is the name of a sound profile.
scene-describe-profile = Geluidsprofiel: { $profile }.

# Said after what a scene holds. { $favourite } is the title of a Sonos favourite.
scene-describe-favourite = Favoriet: { $favourite }.

# { $name } is what was typed. { $command } is a command to type: keep it exactly as it is.
scene-none-saved = Er is geen scene met de naam '{ $name }', en er zijn nog geen scenes opgeslagen. Sla er een op met { $command }.

# { $name } is what was typed. { $scenes } is a list of the scenes there are.
scene-none-called = Er is geen scene met de naam '{ $name }'. Scenes: { $scenes }

# { $name } is the name of a scene.
scene-removed = De scene '{ $name }' is verwijderd. Er is niets veranderd op de speakers.

# { $room } is a room name.
scene-cant-see-rooms = Kon niet nagaan welke kamers er zijn, of hoe { $room } gegroepeerd is. Controleer of de speakers aanstaan en op hetzelfde wifi zitten en probeer het opnieuw.

# { $room } is a room name. { $why } is the reason from the speaker.
scene-cant-read-volume = Kon het volume van { $room } niet lezen ({ $why }). Controleer of de speaker aanstaat en op hetzelfde wifi zit en probeer het opnieuw.

# { $name } is the scene's name. { $sound } and { $profile } are options to type: keep them exactly as they are.
scene-sound-name = Het profiel dat { $sound } opslaat zou '{ $name }' heten, en die naam kan niet voor een profiel worden gebruikt. Kies een andere naam voor de scene, of gebruik { $profile } met een profiel dat je al hebt.

# { $name } is the scene's name. { $sound } and { $profile } are options to type: keep them exactly as they are.
scene-sound-exists = Er is al een profiel met de naam '{ $name }', en { $sound } zou het vervangen. Gebruik { $profile } om dat profiel te gebruiken, of kies een andere naam voor de scene.

# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. { $option } is an option to type: keep it exactly as it is.
scene-save-profile-unused = Het profiel '{ $profile }' bevat niets meer wat gebruikt wordt: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. De scene is niet bewaard. Bewaar het profiel opnieuw, of laat { $option } weg.

# { $why } is the reason from the speaker.
scene-cant-read-favourites = Kon de favorieten niet lezen ({ $why }). Controleer of de kamer aanstaat en op hetzelfde wifi zit en probeer het opnieuw.

# A scene's favourite was removed from the speaker's list. { $title } is its title. { $name } is the scene's name.
scene-favourite-gone = De favoriet '{ $title }' staat niet meer in je Sonos-favorieten, dus de scene '{ $name }' kan die niet starten. Er is niets veranderd. Voeg hem weer toe in de Sonos-app, of bewaar de scene opnieuw met andere muziek.

# Two favourites have the title a scene keeps. { $title } is that title. { $name } is the scene's name.
scene-favourite-twice = Meer dan een van je Sonos-favorieten heet '{ $title }', dus de scene '{ $name }' weet niet welke moet starten. Er is niets veranderd. Geef er een een andere naam in de Sonos-app en probeer het opnieuw.

# { $description } is what the scene holds, as one or two sentences. { $command } is a command to type: keep it exactly as it is.
scene-saved = Opgeslagen. { $description } Om hem uit te voeren, typ je { $command }.

# { $description } is what the scene holds, as one or two sentences.
scene-replaced = De scene met deze naam is vervangen. { $description }

# Said before the lines of what a scene would do. { $name } is the scene's name.
scene-plan-head = Als je { $name } uitvoert, gebeurt dit:

# { $room } is a room name. { $level } is a volume.
scene-plan-volume = { $room } gaat naar volume { $level }.

# { $room } is a room name. { $level } is the volume it goes to. { $asked } is the volume the scene has.
scene-plan-volume-limited = { $room } gaat naar volume { $level }, niet { $asked }, vanwege de volumegrens.

# { $room } is a room name. Said when a room's volume can't be changed.
scene-fixed = { $room } heeft een vast volume, dus het volume blijft zoals het is.

# { $profile } is the name of a sound profile. { $rooms } is a list of room names.
scene-plan-profile = Het geluidsprofiel { $profile } wordt gebruikt voor { $rooms }.

# { $profile } is the name of a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. Said in the plan and in the answer of a run.
scene-profile-unused = Het geluidsprofiel '{ $profile }' bevat niets meer wat gebruikt wordt, dus de scene laat het geluid zoals het is: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. Bewaar het profiel opnieuw om het in deze scene te gebruiken.

# { $profile } is the name of a sound profile. { $count } is how many rooms. { $rooms } is a list of room names whose speakers have none of the settings in it.
scene-profile-unsupported = { $count ->
    [one] { $rooms } heeft geen van de instellingen in het geluidsprofiel '{ $profile }', dus de scene laat het geluid daar zoals het is.
   *[other] { $rooms } hebben geen van de instellingen in het geluidsprofiel '{ $profile }', dus de scene laat het geluid daar zoals het is.
  }

# { $room } is a room name.
scene-plan-leaves = { $room } verlaat de groep waarin het nu speelt.

# { $count } is how many rooms join. { $rooms } is a list of room names. { $lead } is the room that leads the group.
scene-plan-joins = { $count ->
    [one] { $rooms } sluit aan bij { $lead }.
   *[other] { $rooms } sluiten aan bij { $lead }.
  }

# { $lead } is the room that leads the group.
scene-plan-together = De kamers spelen al samen met { $lead }.

# { $title } is the title of a favourite. { $room } is a room name.
scene-plan-favourite = { $title } start in { $room }.

# { $name } is the scene's name. { $count } is how many rooms are missing. { $rooms } is a list of room names. Nothing was changed.
scene-rooms-gone = { $count ->
    [one] Kan { $name } niet uitvoeren. Deze kamer staat niet in het netwerk: { $rooms }. Zet de speaker aan, of sla de scene opnieuw op zonder deze kamer.
   *[other] Kan { $name } niet uitvoeren. Deze kamers staan niet in het netwerk: { $rooms }. Zet de speakers aan, of sla de scene opnieuw op zonder deze kamers.
  }

# { $name } is the scene's name. { $count } is how many rooms did not answer. { $rooms } is a list of room names. Nothing was changed.
scene-rooms-silent = { $count ->
    [one] Kan { $name } niet uitvoeren. Deze kamer antwoordde niet: { $rooms }. Controleer of de speaker aanstaat en op hetzelfde wifi zit en probeer het opnieuw.
   *[other] Kan { $name } niet uitvoeren. Deze kamers antwoordden niet: { $rooms }. Controleer of de speakers aanstaan en op hetzelfde wifi zitten en probeer het opnieuw.
  }

# { $room } is a room name. { $others } is a list of the rooms that play under it. { $command } is a command to type: keep it exactly as it is. Nothing was changed.
scene-room-leads = { $room } leidt een groep met { $others }, en de scene zou die groep uit elkaar halen. Er is niets veranderd. Haal { $room } eerst uit die groep met { $command } en voer de scene daarna opnieuw uit.

# { $count } is how many rooms show the TV. { $rooms } is a list of room names. { $command } is a command to type: keep it exactly as it is.
scene-tv = { $count ->
    [one] { $rooms } toont de tv. Als een kamer in een groep komt, gaat het tv-geluid daar uit. Er is niets veranderd. Wil je toch doorgaan, typ dan { $command }.
   *[other] { $rooms } tonen de tv. Als een kamer in een groep komt, gaat het tv-geluid daar uit. Er is niets veranderd. Wil je toch doorgaan, typ dan { $command }.
  }

# { $name } is the scene's name.
scene-on = Scene { $name } staat aan.

# { $name } is the scene's name.
scene-partly-on = Scene { $name } staat maar gedeeltelijk aan.

# { $command } is a command to type: keep it exactly as it is.
scene-undo-hint = Om het terug te draaien, typ je { $command }. Dat zet de volumes, het geluid en de groepen terug. Het kan muziek die gestart is niet stoppen en brengt niet terug wat eerder speelde.

# { $why } is the reason.
scene-no-undo = Er is niets veranderd, omdat de scene geen manier terug kon bewaren ({ $why }). Controleer of er in de instellingenmap geschreven kan worden en probeer het opnieuw.

# Nothing was changed. Another copy of the program holds the lock on the way back of a scene.
scene-no-undo-busy = Er is niets veranderd. Een ander exemplaar van sonostune is nu met een scene bezig. Probeer het over een moment opnieuw.

# { $why } is the reason. The run itself was done.
scene-undo-maybe-more = De weg terug van deze scene kon na de run niet worden bijgewerkt ({ $why }). Ongedaan maken kan dingen noemen die nooit zijn gebeurd. Dat is veilig: het zet alleen terug wat nog zo staat als de scene het liet.

# { $room } is a room name. { $name } is the name of a scene. { $command } is a command to type: keep it exactly as it is.
scene-undo-elsewhere = Voor { $room } valt niets ongedaan te maken, maar de scene { $name } kun je terugdraaien vanuit een andere kamer. Typ { $command }.

# { $room } is a room name. Nothing was changed.
scene-room-busy = { $room } is bezig met iets anders, zoals een meting, een wekker die zacht aanzwelt of een vastgehouden profiel. Er is niets veranderd. Probeer het opnieuw als het klaar is.

# Another rule or scene is moving rooms. Nothing was changed.
scene-grouping-busy = Een andere regel of scene verplaatst nu kamers. Er is niets veranderd. Probeer het zo meteen opnieuw.

# { $why } is the reason. Nothing was changed.
scene-cant-lock = Kon niet zeker stellen dat niets anders deze kamers verandert ({ $why }). Er is niets veranderd. Controleer of er in de instellingenmap geschreven kan worden en probeer het opnieuw.

# Said when the scene or its way back changed while the program got ready. Nothing was changed.
scene-changed = De scene veranderde terwijl sonostune zich klaarmaakte. Er is niets veranderd. Probeer het opnieuw.

# { $room } is a room name. { $level } is a volume.
scene-did-volume = { $room } staat nu op volume { $level }.

# { $room } is a room name. { $level } is the volume it was set to. { $asked } is the volume the scene has.
scene-did-volume-limited = { $room } staat nu op volume { $level }, niet { $asked }, vanwege de volumegrens.

# { $room } is a room name. { $why } is the reason from the speaker.
scene-failed-volume = Kon het volume van { $room } niet instellen ({ $why }).

# { $room } is a room name. { $now } is the volume it reads now. { $to } is the volume it was set to.
scene-failed-volume-stayed = Het volume van { $room } bleef op { $now } staan toen het op { $to } werd gezet.

# { $count } is how many rooms. { $rooms } is a list of room names.
scene-volumes-not-set = { $count ->
    [one] Het volume van { $rooms } is niet ingesteld.
   *[other] De volumes van { $rooms } zijn niet ingesteld.
  }

# A part of a scene that was not done, in a list: the sound profile.
scene-step-sound = het geluidsprofiel

# A part of a scene that was not done, in a list: putting the rooms together.
scene-step-group = de kamers samenvoegen

# A part of a scene that was not done, in a list: the music.
scene-step-music = de muziek

# { $steps } is a list of what was not done. { $why } is a sentence that says why and what to do.
scene-not-tried = Niet gedaan: { $steps }. { $why }

# Said after the volumes that could not be set. A whole sentence follows it: `scene-why-undo` or `scene-why-unchanged`.
scene-why-volumes = Ze wachten tot elk volume is ingesteld. Voer de scene opnieuw uit.

# Said after the music that was not started. A whole sentence follows it: `scene-why-undo` or `scene-why-unchanged`.
scene-why-group = De muziek start pas als elke kamer is aangesloten. Voer de scene opnieuw uit.

# { $command } is a command to type: keep it exactly as it is. Said only when this run changed something.
scene-why-undo = Om terug te zetten wat veranderd is, typ je { $command }.

# Said when this run changed nothing, so there is no undo to offer.
scene-why-unchanged = Er is niets veranderd.

# { $room } is a room name. { $profile } is the name of a sound profile.
scene-did-sound = { $room } heeft nu het geluidsprofiel { $profile }.

# { $room } is a room name. { $profile } is a profile name. { $why } is the reason.
scene-failed-sound = Kon het geluidsprofiel { $profile } niet gebruiken voor { $room } ({ $why }).

# { $room } is a room name.
scene-did-left = { $room } heeft de oude groep verlaten.

# { $room } is a room name. { $why } is the reason.
scene-failed-leave = Kon { $room } niet uit de oude groep halen ({ $why }).

# { $room } and { $lead } are room names.
scene-did-joined = { $room } speelt nu samen met { $lead }.

# { $room } and { $lead } are room names. { $why } is the reason.
scene-failed-join = { $room } is niet aangesloten bij { $lead } ({ $why }).

# { $count } is how many rooms. { $rooms } is a list of room names.
scene-not-joined = { $count ->
    [one] { $rooms } is niet gevraagd aan te sluiten, omdat de eerste kamer de oude groep niet kon verlaten.
   *[other] { $rooms } zijn niet gevraagd aan te sluiten, omdat de eerste kamer de oude groep niet kon verlaten.
  }

# { $title } is the title of a favourite. { $room } is a room name.
scene-did-started = { $title } speelt in { $room }.

# { $title } is the title of a favourite. { $room } is a room name. { $flag } is an option to type: keep it exactly as it is.
scene-queue-asks = { $title } is niet gestart. Het zou de nummers in de wachtrij van { $room } vervangen. Om dat toe te staan, voer je de scene opnieuw uit met { $flag }.

# { $title } is the title of a favourite. { $room } is a room name. { $why } is the reason.
scene-failed-start = Kon { $title } niet starten in { $room } ({ $why }).

# { $name } is the scene's name.
scene-undone = Scene { $name } is teruggedraaid.

# { $name } is the scene's name.
scene-undone-partly = Scene { $name } is maar gedeeltelijk teruggedraaid.

# Said when taking a scene back found the rooms already as they were.
scene-undo-nothing = Er hoefde niets te veranderen: de kamers zijn al zoals ze waren.

# { $room } is a room name.
scene-undo-gone = { $room } staat nu niet in het netwerk, dus het blijft zoals het is.

# { $room } is a room name. { $level } is a volume.
scene-undo-volume = { $room } staat weer op volume { $level }.

# { $room } is a room name. { $level } is the volume it went back to. { $was } is the volume it had before the scene, which its volume limit now holds back.
scene-undo-volume-limited = { $room } staat weer op volume { $level }, niet { $was }, vanwege de volumegrens.

# { $room } is a room name. { $level } is the volume it should go back to. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-volume = Kon het volume van { $room } niet terugzetten ({ $why }). Typ { $command } om deze kamer opnieuw te proberen, of zet het volume zelf op { $level }.

# { $room } is a room name. { $level } is the volume it has now.
scene-undo-volume-moved = Het volume van { $room } is sindsdien veranderd, dus het blijft op { $level }.

# { $room } is a room name.
scene-undo-sound = Het geluid van { $room } is teruggezet.

# { $room } is a room name. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-sound = Kon het geluid van { $room } niet terugzetten ({ $why }). Typ { $command } om deze kamer opnieuw te proberen, of zet het geluid zelf terug.

# { $room } is a room name.
scene-undo-sound-moved = Het geluid van { $room } is sindsdien veranderd, dus het blijft zoals het is.

# { $room } is a room name.
scene-undo-group = { $room } staat weer waar het stond.

# { $room } is a room name. { $why } is the reason. { $command } is a command to type: keep it exactly as it is.
scene-undo-failed-group = Kon { $room } niet terugzetten in de groep ({ $why }). Typ { $command } om deze kamer opnieuw te proberen, of zet de kamer zelf terug in de groep.

# { $room } is a room name.
scene-undo-group-moved = { $room } is sindsdien naar een andere groep verplaatst, dus het blijft daar.

# { $room } is a room name.
scene-undo-lead-busy = Andere kamers spelen nog samen met { $room }, dus het blijft waar het is.

# { $count } is how many rooms. { $rooms } is a list of room names. Said after a scene that was saved again with other rooms.
scene-undo-lost-group = { $count ->
    [one] { $rooms } deed mee in een eerdere run van deze scene maar zit er nu niet meer in, dus terugdraaien kan de groep niet terugzetten.
   *[other] { $rooms } deden mee in een eerdere run van deze scene maar zitten er nu niet meer in, dus terugdraaien kan de groepen niet terugzetten.
  }

# { $title } is the title of a favourite.
scene-undo-music = { $title } blijft spelen. Terugdraaien kan het niet stoppen en brengt niet terug wat eerder speelde. Zet het op pauze als je het niet wilt.

# { $command } is a command to type: keep it exactly as it is.
cli-scene-none = Er zijn nog geen scenes. Sla er een op met { $command }.

# { $run } and { $save } are commands to type: keep them exactly as they are.
cli-scene-list-hint = Start een scene met { $run }. Sla de kamers zoals ze nu zijn op met { $save }.

# { $name } is the name of a scene. The person types yes to go ahead: keep the word yes as it is.
cli-scene-remove-ask = De scene '{ $name }' verwijderen? Dit kun je niet terugdraaien. Typ yes om door te gaan:

# { $count } is how many rooms. { $rooms } is a list of room names that play now. Said when a room that already plays gets a higher volume: it is heard at once.
scene-plan-loud = { $count ->
    [one] { $rooms } speelt al, dus het wordt meteen luider zodra het volume is ingesteld.
   *[other] { $rooms } spelen al, dus ze worden meteen luider zodra de volumes zijn ingesteld.
  }

# { $count } is how many rooms. { $rooms } is a list of room names that are muted.
scene-plan-muted = { $count ->
    [one] { $rooms } staat gedempt en blijft gedempt. Het volume wordt wel ingesteld, en je hoort het zodra je het dempen van de kamer opheft.
   *[other] { $rooms } staan gedempt en blijven gedempt. De volumes worden wel ingesteld, en je hoort ze zodra je het dempen van de kamers opheft.
  }

# { $room } is a room name. Said after the volume of a muted room was set.
scene-left-muted = { $room } staat gedempt en blijft dat. Het volume is wel ingesteld.

# { $room } is the first room of the scene. { $others } is a list of rooms that play with it and are not in the scene. { $command } is one or more commands to type: keep them exactly as they are. Nothing was changed.
scene-lead-has-others = { $room } leidt { $others }, die niet in de scene zitten, en de muziek van de scene zou daar ook spelen. Er is niets veranderd. Haal ze eerst uit de groep met { $command } en voer de scene daarna opnieuw uit.

# { $room } is the first room of the scene. { $title } is the title of a favourite. { $command } is a command to type: keep it exactly as it is. Nothing was changed.
scene-tv-lead = { $room } toont de tv en { $title } zou dat vervangen. Er is niets veranderd. Wil je toch doorgaan, typ dan { $command }.

# What a scene holds, without its name. { $count } is how many rooms it has. { $rooms } is a list of rooms with their volumes.
scene-holds = { $count ->
    [one] { $rooms }.
   *[other] { $rooms } spelen samen.
  }

# Window: a scene that was picked is not in the list any more. { $name } is its name.
window-scene-gone = De scene '{ $name }' bestaat niet meer. Kijk nog eens in de lijst met scenes.

# Window: the favourite picked for a scene was removed from the speaker's list before Save.
window-scene-save-favourite-gone = De muziek die je koos staat niet meer in je Sonos-favorieten. De scene is niet bewaard. Kies iets anders en bewaar opnieuw.

# Window: saving this room's sound for a scene can't use the name of the scene. { $name } is the scene's name.
window-scene-sound-name = Het geluid van deze kamer kan niet onder de naam '{ $name }' worden bewaard, want die naam kan niet voor een profiel worden gebruikt. Kies een andere naam voor de scene, of kies een profiel dat je hebt.

# Window: a profile with the scene's name is already there. { $name } is the scene's name.
window-scene-sound-exists = Er is al een profiel met de naam '{ $name }', en het geluid van deze kamer bewaren zou het vervangen. Kies een andere naam voor de scene, of kies dat profiel.

# Window: same, for a profile saved before 0.6.0 that holds only a volume, the status light or the touch lock. { $profile } is the profile's name.
window-scene-save-profile-unused = Het profiel '{ $profile }' bevat niets meer wat gebruikt wordt: een profiel stelt het volume, het statuslampje en het aanraakslot niet meer in. De scene is niet bewaard. Bewaar het profiel opnieuw, of kies geen profiel voor de scene.

# Window: the list of scenes is full. { $most } is how many scenes can be kept.
window-scene-too-many = Er zijn al { $most } scenes. Verwijder eerst een scene die je niet gebruikt.

# Window: said when a scene would take rooms that show the TV into a group and nothing was asked first. { $count } is how many rooms. { $rooms } is a list of room names. Nothing was changed.
window-scene-stop-tv = { $count ->
    [one] { $rooms } toont de tv. Meedoen met een groep zet het tv-geluid in die kamer uit. Er is niets veranderd. Voer de scene opnieuw uit en zeg ja om toch door te gaan.
   *[other] { $rooms } tonen de tv. Meedoen met een groep zet het tv-geluid in die kamers uit. Er is niets veranderd. Voer de scene opnieuw uit en zeg ja om toch door te gaan.
  }

# Window: the first room shows the TV and the scene's favourite would replace it. { $room } is a room name. { $title } is the title of a favourite. Nothing was changed.
window-scene-stop-tv-lead = { $room } toont de tv, en { $title } zou dat vervangen. Er is niets veranderd. Voer de scene opnieuw uit en zeg ja om toch door te gaan.

# Window: a room of the scene leads other rooms that are not in it. { $room } is a room name. { $others } is a list of room names. Nothing was changed.
window-scene-stop-room-leads = { $room } leidt een groep met { $others }, en de scene zou die groep uit elkaar halen. Er is niets veranderd. Om { $room } eerst uit die groep te halen, haal je de kamer op de pagina Kamers uit de groep. Voer de scene daarna opnieuw uit.

# Window: the first room of the scene leads other rooms that are not in it. { $room } is a room name. { $others } is a list of room names. Nothing was changed.
window-scene-stop-lead-has-others = { $room } leidt { $others }, die niet in de scene zitten, en de muziek van de scene zou daar ook spelen. Er is niets veranderd. Om ze eerst uit de groep te halen, haal je elk van die kamers op de pagina Kamers uit de groep. Voer de scene daarna opnieuw uit.

# Window: the last line after a scene ran, when Undo is offered.
window-scene-undo-hint = Ongedaan maken zet de volumes, het geluid en de groepen terug. Het kan muziek die gestart is niet stoppen en brengt niet terug wat eerder speelde.

# Window: said when a scene stopped halfway and changed something. Whole sentence.
window-scene-why-undo = Gebruik Ongedaan maken om terug te zetten wat veranderd is.

# Window: nothing was changed. Another program holds the lock on the way back of a scene.
window-scene-no-undo-busy = Er is niets veranderd. Een ander programma is nu met een scene bezig. Probeer het over een moment opnieuw.

# Window: the scene or its way back changed while the app got ready. Nothing was changed.
window-scene-changed = De scene veranderde terwijl hij zich klaarmaakte. Er is niets veranderd. Probeer het opnieuw.

# Window: the favourite was not started because it would replace the queue. { $title } is the title of a favourite. { $room } is a room name.
window-scene-queue-asks = { $title } is niet gestart. Het zou de nummers in de wachtrij van { $room } vervangen. Voer de scene opnieuw uit en zeg ja om dat toe te staan.

# Window: the favourite was not started because the queue changed after the yes. { $title } is the title of a favourite. { $room } is a room name. { $count } is how many songs the queue holds now. The rest of the scene was done.
window-scene-queue-changed = { $count ->
    [one] { $title } is niet gestart. De wachtrij van { $room } is veranderd nadat je ja zei en bevat nu { $count } nummer, dus er is niets weggehaald. De rest van de scene is klaar. Start de scene opnieuw, dan krijg je de vraag nog een keer.
   *[other] { $title } is niet gestart. De wachtrij van { $room } is veranderd nadat je ja zei en bevat nu { $count } nummers, dus er is niets weggehaald. De rest van de scene is klaar. Start de scene opnieuw, dan krijg je de vraag nog een keer.
  }

# Window: said to the next room when a scene, or a save that would replace one, needed a yes and the page was gone. Nothing was changed.
window-scene-not-run = Dit is niet gedaan: het had eerst een ja nodig en je had al een andere kamer gekozen. Er is niets veranderd. Doe het nog een keer als je het nog wilt.

# Window: taking a scene back, a volume could not be put back. { $room } is a room name. { $level } is the volume it should have. { $why } is the reason.
window-scene-undo-failed-volume = Het volume van { $room } kon niet worden teruggezet ({ $why }). Gebruik Ongedaan maken om deze kamer opnieuw te proberen, of zet het volume zelf op { $level }.

# Window: taking a scene back, the sound could not be put back. { $room } is a room name. { $why } is the reason.
window-scene-undo-failed-sound = Het geluid van { $room } kon niet worden teruggezet ({ $why }). Gebruik Ongedaan maken om deze kamer opnieuw te proberen, of verander het geluid zelf.

# Window: taking a scene back, a room could not be put back in its group. { $room } is a room name. { $why } is the reason.
window-scene-undo-failed-group = { $room } kon niet terug in zijn groep worden gezet ({ $why }). Gebruik Ongedaan maken om deze kamer opnieuw te proberen, of zet de kamer zelf terug in de groep.

# Window: the list of scenes was written by a newer version of the app.
window-scenes-newer = Je scenes zijn bewaard door een nieuwere versie van deze app, dus ze blijven zoals ze zijn. Werk de app bij om ze te gebruiken.

# Window: the list of scenes can't be read.
window-scenes-damaged = Je scenes kunnen niet worden gelezen, dus er worden er geen getoond en er wordt niets overheen bewaard. Hoe je de lijst herstelt of verwijdert, staat op https://github.com/nijkampr/sonostune/blob/main/docs/scenes.md#your-files

# Window: part of the question before a scene runs. { $count } is how many rooms. { $rooms } is a list of room names.
window-scene-ask-tv = { $count ->
    [one] { $rooms } toont de tv. Meedoen met een groep zet het tv-geluid in die kamer uit.
   *[other] { $rooms } tonen de tv. Meedoen met een groep zet het tv-geluid in die kamers uit.
  }

# Window: part of the question before a scene runs. { $room } is a room name. { $title } is the title of a favourite.
window-scene-ask-tv-lead = { $room } toont de tv, en { $title } zou dat vervangen.

# Window: part of the question before a scene runs. { $title } is the title of a favourite. { $room } is a room name. { $count } is how many songs are in its queue.
window-scene-ask-queue = { $count ->
    [one] { $title } zou het nummer in de wachtrij van { $room } vervangen. Dat krijg je niet terug.
   *[other] { $title } zou de { $count } nummers in de wachtrij van { $room } vervangen. Die krijg je niet terug.
  }

# Window: the demo does not keep scenes.
window-scene-demo-no-save = De demo bewaart of verwijdert geen scenes. Op je eigen speakers kan dat wel.

# Window: said after a scene was saved. { $description } is what the scene holds, as one or two sentences.
window-scene-saved = Opgeslagen. { $description } Gebruik Uitvoeren om hem te starten.

# Window: the heading over the scenes on the Rooms page.
window-scenes-title = Scenes

# Window: under the heading of the scenes.
window-scenes-intro = Een scene zet kamers samen op de volumes die je kiest, met een geluid en muziek als je wilt. Eén tik voert hem uit.

# Window: there are no scenes yet.
window-scenes-none = Je hebt nog geen scenes. Bewaar de kamers zoals ze nu spelen met het formulier hieronder.

# Window: while the list of scenes is read.
window-scenes-reading = je scenes worden gelezen

# Window: the button that runs a scene.
window-scene-run = Uitvoeren

# Window: what a screen reader says for the Run button of a scene. { $name } is the scene's name.
window-scene-run-about = Voer de scene { $name } uit

# Window: what a screen reader says for the Remove button of a scene. { $name } is the scene's name.
window-scene-remove-about = Verwijder de scene { $name }

# Window: said while a scene runs. { $name } is the scene's name.
window-scene-running = { $name } wordt uitgevoerd

# Window: said while the last scene is taken back.
window-scene-undoing = Wat de laatste scene veranderde wordt teruggezet

# Window: said while a scene is saved. { $name } is the scene's name.
window-scene-saving = { $name } wordt bewaard

# Window: said while a scene is removed. { $name } is the scene's name.
window-scene-removing = { $name } wordt verwijderd

# Window: what a screen reader says for the Undo button after a scene.
window-scene-undo-about = Maak de laatste scene ongedaan

# Window: the hover text of Undo after a scene.
window-scene-undo-tip = Zet de volumes, het geluid en de groepen van vóór de scene terug.

# Window: the title of the question before a scene runs.
window-scene-run-title = Deze scene uitvoeren?

# Window: the question before a scene runs. { $said } is one or two sentences about what would happen. { $name } is the scene's name.
window-scene-run-question = { $said } '{ $name }' toch uitvoeren?

# Window: the answer that runs the scene.
window-scene-run-yes = Uitvoeren

# Window: the answer that leaves everything as it is.
window-scene-run-no = Niet uitvoeren

# Window: the title of the question before a scene is removed.
window-scene-remove-title = Deze scene verwijderen?

# Window: the question before a scene is removed. { $name } is the scene's name.
window-scene-remove-question = De scene '{ $name }' verwijderen? Dit kun je niet terugdraaien. Er verandert niets op je speakers.

# Window: the title of the question before a scene is replaced.
window-scene-replace-title = Deze scene vervangen?

# Window: the question before a scene is replaced by the rooms as they are now. { $name } is the scene's name.
window-scene-replace-question = Er is al een scene met de naam '{ $name }'. Vervang je hem door deze kamers? De oude krijg je niet terug.

# Window: the answer that replaces the scene.
window-scene-replace-yes = Vervangen

# Window: the answer that keeps the old scene.
window-scene-replace-no = Oude houden

# Window: the heading of the form that saves a scene.
window-scene-save-heading = Deze kamers als scene bewaren

# Window: under the heading of the form that saves a scene.
window-scene-save-note = Dit bewaart de groep waarin deze kamer speelt en hoe luid elke kamer nu is. Een kamer die alleen speelt, wordt een scene met één kamer.

# Window: the hint in the box for the name of a scene.
window-scene-name-hint = Naam

# Window: the name of the choice of what a scene does with the sound.
window-scene-sound-label = Geluid

# Window: a choice: the scene leaves the sound as it is.
window-scene-sound-as-is = Zoals het is

# Window: a choice: the scene keeps the sound of this room.
window-scene-sound-this-room = Geluid van deze kamer

# Window: a choice: the scene uses a sound profile.
window-scene-sound-profile = Een profiel

# Window: the name of the choice of a sound profile for a scene.
window-scene-profile-label = Profiel

# Window: the name of the choice of a favourite that a scene starts.
window-scene-favourite-label = Muziek om te starten

# Window: the choice of no music.
window-scene-favourite-none = Geen

# Window: the favourites could not be read.
window-scene-favourites-unread = De favorieten konden niet worden gelezen, dus een scene kan er nu geen starten.

# Window: the button that saves a scene.
window-scene-save = Scene bewaren

# Window: said when Save scene is pressed with no name.
window-scene-save-no-name = Geef de scene eerst een naam.

# Window: the action that removes a scene from the list.
window-scene-remove = Verwijderen

# Window: while the favourites for the form are read.
window-scene-reading-options = de favorieten worden gelezen

## Gathering rooms into one group, and taking a group apart (src/app/gather.rs)

# { $room } is the room you control.
gather-no-other = Er is geen andere kamer om { $room } mee te groeperen. Controleer of de andere speakers aanstaan en op hetzelfde wifi-netwerk zitten.

# { $count } is how many rooms. { $rooms } is a list of room names. { $lead } is the room that leads the group.
gather-joined = { $count ->
    [one] { $rooms } is aangesloten bij { $lead }.
   *[other] { $rooms } zijn aangesloten bij { $lead }.
  }

# { $count } is how many rooms. { $rooms } is a list of room names. { $lead } is the room that leads the group.
gather-already = { $count ->
    [one] { $rooms } speelt al samen met { $lead } en is dus niet nog een keer aangesloten.
   *[other] { $rooms } spelen al samen met { $lead } en zijn dus niet nog een keer aangesloten.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-busy = { $count ->
    [one] { $rooms } is bezig met iets anders, zoals een meting of een profiel dat wordt vastgehouden, en is dus overgeslagen. Probeer het opnieuw als het klaar is.
   *[other] { $rooms } zijn bezig met iets anders, zoals een meting of een profiel dat wordt vastgehouden, en zijn dus overgeslagen. Probeer het opnieuw als het klaar is.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-unreadable = { $count ->
    [one] Kon niet zien wat { $rooms } speelt, dus die is overgeslagen. Aansluiten kan de muziek daar stoppen of de sessie van een andere app beëindigen.
   *[other] Kon niet zien wat { $rooms } spelen, dus die zijn overgeslagen. Aansluiten kan de muziek daar stoppen of de sessie van een andere app beëindigen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-tv = { $count ->
    [one] { $rooms } staat op de tv. Als die kamer aansluit, gaat het tv-geluid daar uit, dus die is overgeslagen.
   *[other] { $rooms } staan op de tv. Als die kamers aansluiten, gaat het tv-geluid daar uit, dus die zijn overgeslagen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-line-in = { $count ->
    [one] { $rooms } speelt van de line-in. Als die kamer aansluit, stopt dat geluid, dus die is overgeslagen.
   *[other] { $rooms } spelen van de line-in. Als die kamers aansluiten, stopt dat geluid, dus die zijn overgeslagen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-playing = { $count ->
    [one] { $rooms } speelt iets, en door aan te sluiten stopt dat, dus die is overgeslagen.
   *[other] { $rooms } spelen iets, en door aan te sluiten stopt dat, dus die zijn overgeslagen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-session = { $count ->
    [one] { $rooms } heeft een sessie van een andere app (de Spotify-app of AirPlay). Als die kamer aansluit, eindigt de sessie en stopt de muziek, en sonostune kan de sessie niet terugzetten. Daarom is die kamer overgeslagen.
   *[other] { $rooms } hebben een sessie van een andere app (de Spotify-app of AirPlay). Als die kamers aansluiten, eindigen de sessies en stopt de muziek, en sonostune kan de sessies niet terugzetten. Daarom zijn die kamers overgeslagen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names.
gather-left-in-group = { $count ->
    [one] { $rooms } speelt al samen met andere kamers. Door aan te sluiten gaat die kamer uit die groep, dus die is overgeslagen.
   *[other] { $rooms } spelen al samen met andere kamers. Door aan te sluiten gaan die kamers uit die groepen, dus die zijn overgeslagen.
  }

# { $count } is how many rooms were left out. { $rooms } is a list of room names. { $command } is a command to type: keep it exactly as it is.
gather-left-leads = { $count ->
    [one] { $rooms } leidt andere kamers, en door aan te sluiten valt die groep uit elkaar, dus die is overgeslagen. Om eerst een kamer uit zijn groep te halen, voer je bijvoorbeeld uit: { $command }
   *[other] { $rooms } leiden andere kamers, en door aan te sluiten vallen die groepen uit elkaar, dus die zijn overgeslagen. Om eerst een kamer uit zijn groep te halen, voer je bijvoorbeeld uit: { $command }
  }

# { $room } is the room that was left out. { $command } is a command to type: keep it exactly as it is.
gather-left-cut-short = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus die kamer is overgeslagen. Om de kamer terug te zetten, typ je: { $command }

# { $rooms } is a list of room names, only the ones the option brings. { $flag } is an option to type: keep it exactly as it is.
gather-anyway-hint = Wil je { $rooms } toch laten aansluiten, voer dan hetzelfde commando uit met { $flag }.

# { $room } is the room that did not join. { $lead } is the room that leads the group. { $why } is the reason from the speaker.
gather-failed = Kon { $room } niet laten aansluiten bij { $lead } ({ $why }). Voer hetzelfde commando nog eens uit om het opnieuw te proberen.

# { $why } is the reason from the speaker or the computer.
gather-unsure = Kon niet zeker weten dat { $room } is aangesloten bij { $lead } ({ $why }). Kijk in de Sonos-app.

# { $rooms } is a list of room names. Said when Ctrl-C came before every room was tried.
gather-not-tried = Gestopt voordat deze kamers aan de beurt waren om aan te sluiten: { $rooms }. Voer hetzelfde commando nog eens uit om verder te gaan.

# { $room } is a room name. { $ungroup } and { $tv } are commands to type: keep them exactly as they are.
gather-tv-gone = Het tv-geluid van { $room } staat uit zolang de kamer in een groep zit. Om het terug te krijgen, voer je { $ungroup } uit en daarna { $tv }.

gather-group-unknown = Kon niet lezen hoe de kamers nu zijn gegroepeerd. Kijk in de Sonos-app.

gather-some-failed = Niet elke kamer is aangesloten. Kijk bij de kamers die hierboven staan.

# { $room } is a room that something cut short and left changed. { $command } is a command to type: keep it exactly as it is.
gather-note-pending = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus er is geen kamer aangesloten. Zet die kamer eerst terug. Om de kamer terug te zetten, typ je: { $command }

# { $count } is how many rooms left. { $rooms } is a list of room names. { $lead } is the room that keeps the music.
gather-ungrouped = { $count ->
    [one] { $rooms } speelt nu alleen. { $lead } houdt de muziek.
   *[other] { $rooms } spelen nu alleen. { $lead } houdt de muziek.
  }

# { $why } is the reason from the speaker.
gather-leave-failed = Kon { $room } niet uit de groep halen ({ $why }). Voer hetzelfde commando nog eens uit om het opnieuw te proberen.

# { $why } is the reason from the speaker or the computer.
gather-leave-unsure = Kon niet zeker weten dat { $room } uit de groep is gegaan ({ $why }). Kijk in de Sonos-app.

# { $rooms } is a list of room names. Said when Ctrl-C came before every room was tried.
gather-leave-not-tried = Gestopt voordat deze kamers aan de beurt waren om uit de groep te gaan: { $rooms }. Voer hetzelfde commando nog eens uit om verder te gaan.

# { $count } is how many rooms. { $rooms } is a list of room names.
gather-stays-busy = { $count ->
    [one] { $rooms } is bezig met iets anders, zoals een meting of een profiel dat wordt vastgehouden, en blijft dus in de groep. Probeer het opnieuw als het klaar is.
   *[other] { $rooms } zijn bezig met iets anders, zoals een meting of een profiel dat wordt vastgehouden, en blijven dus in de groep. Probeer het opnieuw als het klaar is.
  }

# { $room } is the room that stays. { $command } is a command to type: keep it exactly as it is.
gather-stays-cut-short = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus die kamer blijft in de groep. Om de kamer terug te zetten, typ je: { $command }

# { $lead } is the room that leads the group. { $rooms } is a list of room names.
gather-still-with = { $lead } speelt nog samen met { $rooms }.

gather-leave-some-failed = Niet elke kamer is uit de groep gegaan. Kijk bij de kamers die hierboven staan.

# { $command } is a command to type: keep it exactly as it is.
gather-here-no-rooms = { $here } heeft de namen nodig van de kamers die moeten aansluiten, bijvoorbeeld: { $command }

# { $all } is an option to type: keep it exactly as it is.
gather-all-with-rooms = { $all } betekent elke kamer, dus je kunt het niet met kamernamen gebruiken. Laat een van de twee weg.

gather-here-and-all = { $here } en { $all } kun je niet samen gebruiken. Gebruik { $here } met kamernamen, of { $all } alleen.

# { $command } is a command to type: keep it exactly as it is.
gather-needs-here = group neemt een kamer. Om meer kamers naar deze kamer te halen, voer je bijvoorbeeld uit: { $command }

gather-anyway-alone = { $anyway } kan alleen samen met { $here } of { $all }.

# { $command } is a command to type: keep it exactly as it is.
gather-group-which = Zeg welke kamer deze kamer moet volgen, of gebruik { $here } of { $all }. Bijvoorbeeld: { $command }

cli-gather-stopping = Stoppen na de kamer die nu verandert. Kamers die al veranderd zijn, blijven zoals ze zijn. Een moment.

cli-gather-quitting = Meteen afsluiten. Een kamer kan half klaar zijn, dus kijk in de Sonos-app naar de groep.

# Ctrl-C is a key combination: keep it. { $why } is the reason from the computer.
cli-gather-no-ctrlc = Kon Ctrl-C niet instellen ({ $why }), dus er is niets veranderd. Probeer het opnieuw.

## Several rooms at once on the Rooms page of the window and the phone (src/app/gather_window.rs, src/ui/gui/phone_rooms.rs)

# The action on the Rooms page that opens a list of the other rooms, each with a switch. The ... means it opens a list.
window-rooms-gather = Kamers hierheen halen...

# Under the action: what it does, said before you tap.
window-rooms-gather-note = Zet de kamers aan die samen met deze kamer moeten spelen. Ze spelen wat deze kamer speelt. Als een kamer iets kwijtraakt door mee te doen, zoals zijn eigen muziek of zijn groep, krijg je eerst een vraag. Een kamer die bezig is, andere kamers leidt of door een afgebroken actie is veranderd, blijft erbuiten. Het antwoord zegt waarom.

# Said over the switches when some rooms play together with this room already. { $rooms } is a list of room names.
window-rooms-gather-already = Spelen hier al mee: { $rooms }.

# The button under the switches. { $count } is how many rooms are switched on.
window-rooms-do-gather = { $count ->
    [one] Haal deze kamer hierheen
   *[other] Haal { $count } kamers hierheen
  }

# The same button while no room is switched on: it can't be pressed yet.
window-rooms-do-gather-none = Zet eerst kamers aan

# The action that lets every room of a group of three or more play on its own, and what it does.
window-rooms-dissolve = Laat elke kamer zelf spelen
window-rooms-dissolve-note = Elke kamer van deze groep speelt weer zelf. De kamer die de groep leidt, houdt de muziek. Een kamer die met iets anders bezig is, blijft in de groep.
window-dissolve-tip = Elke kamer van de groep speelt weer zelf.

# Said at the top of the Rooms page while the action just tapped runs.
window-rooms-working-dissolve = De groep wordt opgeheven...

# The question after rooms were left out that could still join, if the person says yes. The sentences under it say what each room loses.
window-gather-offer-title = Toch laten aansluiten?

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-playing = { $count ->
    [one] { $rooms } speelt zelf iets. Als die kamer aansluit, stopt dat.
   *[other] { $rooms } spelen zelf iets. Als die kamers aansluiten, stopt dat.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-tv = { $count ->
    [one] { $rooms } staat op de tv. Als die kamer aansluit, gaat het tv-geluid daar uit.
   *[other] { $rooms } staan op de tv. Als die kamers aansluiten, gaat het tv-geluid daar uit.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-line-in = { $count ->
    [one] { $rooms } speelt van de line-in. Als die kamer aansluit, stopt dat geluid.
   *[other] { $rooms } spelen van de line-in. Als die kamers aansluiten, stopt dat geluid.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-session = { $count ->
    [one] { $rooms } heeft een sessie van een andere app (de Spotify-app of AirPlay). Als die kamer aansluit, eindigt de sessie en stopt de muziek, en sonostune kan de sessie niet terugzetten.
   *[other] { $rooms } hebben een sessie van een andere app (de Spotify-app of AirPlay). Als die kamers aansluiten, eindigen de sessies en stopt de muziek, en sonostune kan de sessies niet terugzetten.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-unreadable = { $count ->
    [one] Kon niet zien wat { $rooms } speelt. Als die kamer aansluit, stopt wat daar speelt. Heeft die kamer een sessie van een andere app (de Spotify-app of AirPlay), dan kan sonostune die niet terugzetten.
   *[other] Kon niet zien wat { $rooms } spelen. Als die kamers aansluiten, stopt wat daar speelt. Heeft een van die kamers een sessie van een andere app (de Spotify-app of AirPlay), dan kan sonostune die niet terugzetten.
  }

# { $count } is how many rooms. { $rooms } is a list of room names.
window-gather-offer-in-group = { $count ->
    [one] { $rooms } speelt al samen met andere kamers. Als die kamer aansluit, gaat hij uit die groep.
   *[other] { $rooms } spelen al samen met andere kamers. Als die kamers aansluiten, gaan ze uit die groepen.
  }

# The two answers to the question. { $count } is how many rooms would join.
window-gather-offer-yes = { $count ->
    [one] Haal deze kamer toch hierheen
   *[other] Haal deze kamers toch hierheen
  }
window-gather-offer-no = Nee, sla ze over

# What the answer says, in words for the window and the phone: no command to type. { $room } is a room name, { $lead } the room that leads the group, { $why } the reason from the speaker.
window-gather-failed = Kon { $room } niet laten aansluiten bij { $lead } ({ $why }). Haal de kamer nog eens hierheen om het opnieuw te proberen.

# { $rooms } is a list of room names. Said when the person stopped before every room was tried.
window-gather-not-tried = Gestopt voordat { $rooms } kon aansluiten. Haal de kamers nog eens hierheen om verder te gaan.

# { $room } is a room name. { $button } is the name of a button on the Rooms page: keep it exactly as it is.
window-gather-tv-gone = Het tv-geluid van { $room } staat uit zolang de kamer in een groep zit. Om het terug te krijgen, kies je de kamer op de pagina Kamers en tik je op { $button }. Kies daarna in de Sonos-app de tv.

# { $room } is the room that was left out.
window-gather-left-cut-short = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus die kamer is overgeslagen. Kies { $room } op de pagina Kamers: de kamer wordt teruggezet als hij opent. Haal hem daarna nog eens hierheen.

# { $count } is how many rooms were left out. { $rooms } is a list of room names. { $button } is the name of a button on the Rooms page: keep it exactly as it is.
window-gather-left-leads = { $count ->
    [one] { $rooms } leidt andere kamers, en door aan te sluiten valt die groep uit elkaar, dus die is overgeslagen. Om de kamer eerst uit zijn groep te halen, kies je hem op de pagina Kamers en tik je op { $button }.
   *[other] { $rooms } leiden andere kamers, en door aan te sluiten vallen die groepen uit elkaar, dus die zijn overgeslagen. Om de kamers eerst uit hun groep te halen, kies je elke kamer op de pagina Kamers en tik je op { $button }.
  }

# { $room } is the room that something cut short left changed. Nothing was changed.
window-gather-note-pending = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus er is niets veranderd. Kies { $room } op de pagina Kamers: de kamer wordt teruggezet als hij opent. Probeer het daarna opnieuw.

# Nothing was changed: a room that was picked is gone from the network.
window-gather-room-gone = Een van de kamers die je koos is nu niet te vinden, dus er is niets veranderd. Wacht even tot de lijst is bijgewerkt en kies de kamers dan opnieuw.

# { $room } is the room that stays in the group. { $why } is the reason from the speaker.
window-gather-leave-failed = Kon { $room } niet uit de groep halen ({ $why }). Probeer het opnieuw.

# { $rooms } is a list of room names. Said when the person stopped before every room was tried.
window-gather-leave-not-tried = Gestopt voordat { $rooms } kon vertrekken. Doe het nog eens om verder te gaan.

# { $room } is the room that stays in the group.
window-gather-stays-cut-short = Een afgebroken actie heeft { $room } veranderd achtergelaten, dus die blijft in de groep. Kies { $room } op de pagina Kamers: de kamer wordt teruggezet als hij opent.

# The songs inside a Sonos playlist (`sonostune playlists 2`, and Look inside in the window). { $title } is the playlist's name.
# { $title } is a favourite from a music service: the speaker doesn't keep its songs.
inside-not-sonos = "{ $title }" komt van een muziekdienst, dus de speaker weet niet welke nummers erin staan. Speel hem af om hem te horen, of open hem in de app van de muziekdienst zelf.

# { $title } is the playlist's name. { $next } is what to do, a whole sentence. Said when the speaker's list no longer has it.
inside-gone = De Sonos-afspeellijst "{ $title }" staat niet meer op de speaker. { $next }

# { $title } is the playlist's name. { $why } is the reason from the speaker.
inside-cant-read = Kon de nummers in "{ $title }" niet lezen ({ $why }). Probeer het zo meteen opnieuw.

# { $title } is the playlist's name.
inside-slow = De speaker deed te lang over het antwoord over "{ $title }". Controleer of hij aan staat en op hetzelfde netwerk zit, en probeer het dan opnieuw.

# { $title } is the playlist's name. Nobody sees this: the person went to another page, so the read was stopped.
inside-stopped = Gestopt met kijken in "{ $title }".

# { $title } is the playlist's name.
inside-empty = Er staan geen nummers in "{ $title }". Zet nummers erin in de Sonos-app en kijk dan opnieuw.

# The name shown for a song the speaker lists without a title.
inside-untitled = (geen titel)

# { $title } is the playlist's name. { $count } is how many songs are shown.
inside-heading = { $count ->
    [one] Eén nummer in "{ $title }":
   *[other] { $count } nummers in "{ $title }":
  }

# { $shown } is how many songs are shown. { $total } is how many the playlist holds.
inside-first-part = { $shown ->
    [one] Je ziet het eerste nummer van { $total }. Open de Sonos-app om de rest te zien.
   *[other] Je ziet de eerste { $shown } van { $total } nummers. Open de Sonos-app om de rest te zien.
  }

# { $shown } is how many songs are shown. The speaker did not say how many the playlist holds, so there may be more.
inside-first-part-unknown = { $shown ->
    [one] Je ziet het eerste nummer. Er zijn er misschien meer: open de Sonos-app om de rest te zien.
   *[other] Je ziet de eerste { $shown } nummers. Er zijn er misschien meer: open de Sonos-app om de rest te zien.
  }

# { $count } is how many entries the speaker listed without the details needed to show them.
inside-left-out = { $count ->
    [one] Eén onderdeel is weggelaten omdat de speaker er geen gegevens bij gaf.
   *[other] { $count } onderdelen zijn weggelaten omdat de speaker er geen gegevens bij gaf.
  }

window-inside-look = Kijk erin
# { $title } is a favourite or playlist name.
window-inside-look-about = Kijk in { $title }
# { $title } is a favourite or playlist name.
window-inside-look-tip = Toont de nummers in { $title }. Er verandert niets en er speelt niets.
# { $title } is a playlist name. A quiet line while the songs are read.
window-inside-reading = de nummers in { $title } worden gelezen
window-inside-close = Sluit de lijst
# { $title } is a playlist name.
window-inside-close-about = Sluit de nummers in { $title }
# { $number } is the place of the song in the playlist. { $title } is the song's title.
window-inside-song = { $number }. { $title }
window-filter-hint = filter op naam
window-filter-tip = Typ een deel van een naam om alleen de favorieten en afspeellijsten te tonen met dat in hun naam. Hoofdletters en accenten maken niet uit.
# { $query } is what the person typed.
window-filter-none = Niets gevonden met "{ $query }" in de naam.
window-filter-clear = Wis het filter

# { $command } is the command to run again. The second sentence of inside-gone on the command line.
inside-gone-next-command = Voer { $command } opnieuw uit om te zien wat er nu is.
# { $button } is the name of the button that reads the lists again. The second sentence of inside-gone in the window.
inside-gone-next-window = Kies '{ $button }' om te zien wat er nu is.
# { $shown } is how many songs were read, { $total } how many the speaker says there are. The speaker gave no more songs than these.
inside-short = De speaker stopte na { $shown } van { $total } nummers. Probeer het zo meteen opnieuw, of open de Sonos-app om de rest te zien.
# { $shown } is how many songs were read, { $total } how many the speaker says there are. A later part could not be read.
inside-failed-later = Je ziet { $shown } van { $total } nummers. De rest kon niet gelezen worden. Probeer het zo meteen opnieuw.
# { $shown } is how many songs were read. The speaker did not say how many there are, so there may be more. A later part could not be read.
inside-failed-later-unknown = Je ziet { $shown } nummers. De rest kon niet gelezen worden en er zijn er misschien meer. Probeer het zo meteen opnieuw.
window-inside-more = Toon meer nummers
# { $title } is a playlist name.
window-inside-more-about = Toon meer nummers van { $title }
# { $shown } is how many songs are on the page now, { $total } how many were read.
window-inside-shown = { $shown } van { $total } nummers getoond

## Deleting a Sonos playlist (src/app/playlist_edit.rs)

# { $name } is the name of a Sonos playlist.
playlist-delete-ask = Hiermee verwijder je de Sonos-afspeellijst "{ $name }". Je kunt dit niet terugzetten.
# { $name } is the name of a Sonos playlist.
playlist-deleted = De Sonos-afspeellijst "{ $name }" is verwijderd.
# { $name } is the name of a Sonos playlist. { $command } is a command to type.
playlist-changed = De afspeellijsten zijn veranderd sinds je ze bekeek, en "{ $name }" staat er niet meer zoals eerst. Er is niets verwijderd. Voer { $command } uit om opnieuw te kijken en probeer het dan nog eens.
# { $name } is the name of what was picked. It is not a Sonos playlist, for example a favourite or a playlist from a music service.
playlist-not-sonos = "{ $name }" is geen Sonos-afspeellijst, dus sonostune verwijdert het niet. Er is niets veranderd. Een afspeellijst van een muziekdienst verwijder je in de eigen app van die dienst.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The speaker said yes, but the list read back still has it.
playlist-still-there = De speaker zei ja, maar "{ $name }" staat nog in de lijst. Voer { $command } uit om te zien of hij weg is en probeer het anders nog eens.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The speaker said yes, but the list could not be read afterwards.
playlist-unconfirmed = De speaker zei ja, maar sonostune kon de lijst daarna niet lezen en kan dus niet zeggen dat "{ $name }" weg is. Voer { $command } uit om het te controleren.
# { $name } is the name of a Sonos playlist. { $command } is a command to type. The answer to the delete never came, and the list could not be read either.
playlist-no-answer = De speaker gaf geen antwoord en de lijst kon niet gelezen worden, dus sonostune kan niet zeggen of "{ $name }" weg is. Voer { $command } uit om het te controleren.
# { $name } is the name of a Sonos playlist. The answer to the delete never came, and the list still has the playlist.
playlist-not-deleted = De speaker gaf geen antwoord en "{ $name }" staat nog in de lijst, dus hij is niet verwijderd. Probeer het nog eens.
# { $query } is what was typed. { $command } is a command to type.
playlist-delete-whole-name = "{ $query }" is maar een deel van een naam. Om een afspeellijst te verwijderen geef je de hele naam of het nummer. Voer { $command } uit om ze te zien.
# { $query } is the number that was typed, { $name } the playlist that has this number, { $number } the number of the playlist that is called { $query }.
playlist-delete-number-or-name = "{ $query }" is het nummer van "{ $name }", en een andere afspeellijst heet "{ $query }". Er is niets verwijderd. Om "{ $name }" te verwijderen geef je de naam. Om de lijst die "{ $query }" heet te verwijderen geef je het nummer: { $number }.
speaker-cant-edit-playlists = deze speaker kan zijn afspeellijsten niet veranderen
# { $command } is a command to type.
speaker-playlist-delete-no = De speaker zei nee tegen het verwijderen van die afspeellijst. Voer { $command } uit om te zien of hij er nog staat en probeer het dan nog eens.

## Deleting a Sonos playlist in the window (src/ui/gui/favourites.rs)

# The action under the open Queue word of a Sonos playlist (not of a favourite or a service's playlist). It asks first.
window-playlist-delete = Afspeellijst verwijderen
# { $title } is a playlist name. What a screen reader hears for the action.
window-playlist-delete-about = De afspeellijst { $title } verwijderen
# { $title } is a playlist name.
window-playlist-delete-tip = Verwijdert de Sonos-afspeellijst { $title } van de speaker. Je krijgt eerst een vraag. Je kunt dit niet terugzetten.
# The title of the question before a Sonos playlist is deleted.
window-playlist-delete-title = De afspeellijst verwijderen?
# The answer that deletes it.
window-playlist-delete-yes = Verwijderen
# The answer that leaves the playlist as it is, the safe one. On the phone it comes first; on the computer Delete is left of it.
window-playlist-delete-keep = Houden
# { $title } is a playlist name. A quiet line in the open row while the speaker deletes it.
window-playlist-deleting = { $title } wordt verwijderd.
# { $title } is a playlist name. The list was read again before the delete and the playlist was not there as it was shown.
window-playlist-delete-changed = De afspeellijsten zijn veranderd sinds je keek, en "{ $title }" staat er niet meer zoals eerst. Er is niets verwijderd. De lijst wordt opnieuw gelezen.
# { $title } is a playlist name. The speaker said no.
window-playlist-delete-no = De speaker zei nee tegen het verwijderen van "{ $title }", dus er is niets veranderd. Probeer het zo meteen opnieuw.
# { $title } is a playlist name. { $button } is the name of the button that reads the list again (window-phone-favourites-reload). The speaker said yes but the list still has it.
window-playlist-delete-still-there = De speaker zei ja, maar "{ $title }" staat nog in zijn lijst. Kies '{ $button }' om dat te controleren en probeer het dan nog eens als de lijst er nog staat.
# { $title } is a playlist name. The answer got lost and the list still has the playlist.
window-playlist-delete-lost = De speaker gaf geen antwoord en "{ $title }" staat nog in zijn lijst, dus de afspeellijst is niet verwijderd. Probeer het nog eens.
# { $title } is a playlist name. The speaker said yes but the list could not be read afterwards. The page reads it again.
window-playlist-delete-cant-tell = De speaker zei ja, maar zijn lijst kon daarna niet worden gelezen, dus we weten niet of "{ $title }" weg is. De lijst wordt opnieuw gelezen. Staat de afspeellijst er nog, probeer het dan nog eens.
# { $title } is a playlist name. The answer got lost and the list could not be read either. The page reads it again.
window-playlist-delete-cant-tell-no-answer = De speaker gaf geen antwoord en zijn lijst kon niet worden gelezen, dus we weten niet of "{ $title }" weg is. De lijst wordt opnieuw gelezen. Staat de afspeellijst er nog, probeer het dan nog eens.
# { $title } is a playlist name. { $why } is the reason. The delete did not start, so nothing was changed.
window-playlist-delete-failed = Kon "{ $title }" niet verwijderen ({ $why }). Er is niets veranderd. Probeer het zo meteen opnieuw.
# The demo has no real playlists. Nothing was sent.
window-playlist-delete-demo = De demo heeft geen echte afspeellijsten, dus er wordt niets verwijderd. Start sonostune zonder --demo om er een op je speaker te verwijderen.

# The heading of the stats for nerds report.
nerds-title = Statistieken voor nerds
# The first line of the report when the speakers counted no errors.
nerds-verdict-clean = Geen fouten gezien.
# { $list } is a list of speakers, each named by room, job and model, that had errors or dropped packets between the two looks.
nerds-verdict-errors = Fouten gezien bij { $list }.
# { $list } is a list of speakers, each named by room, job and model, whose answers did not all come. They had no errors or drops.
nerds-verdict-missed = Een deel van de antwoorden bleef uit bij { $list }.
# { $errors } and { $missed } are lists of speakers, each named by room, job and model: those with errors or drops, and those whose answers did not all come.
nerds-verdict-errors-and-missed = Fouten gezien bij { $errors }. Ook bleven er antwoorden uit bij { $missed }.
# The first line when no errors were seen on the speakers we could read, and some rooms could not be read at all (the next line says how many).
nerds-verdict-partly-rooms = Op de speakers die we konden lezen zagen we geen fouten.
# { $rooms } is a whole number: how many rooms could not be read, so their speakers are not in the report.
nerds-rooms-unread = { $rooms ->
    [one] Eén kamer kon niet gelezen worden, dus die staat niet in dit overzicht. Kijk of de speakers aan staan en probeer het daarna opnieuw.
   *[other] { $rooms } kamers konden niet gelezen worden, dus die staan niet in dit overzicht. Kijk of de speakers aan staan en probeer het daarna opnieuw.
  }
# Said under the first line when errors or missed answers are named there and some speakers gave no count of errors. { $list } is a list of speakers, each named by room, job and model.
nerds-also-not-checked = We konden { $list } niet op fouten controleren.
# { $list } is a list of speakers, each named by room, job and model, that gave no count of errors. { $others } is some (there are speakers that did) or none.
nerds-verdict-partly = { $others ->
    [none] We konden geen enkele speaker op fouten controleren. Probeer het zo nog eens.
   *[some] We konden { $list } niet op fouten controleren. Bij de andere speakers zagen we geen fouten.
  }
# The first line when no speaker gave any number.
nerds-verdict-none = We konden de cijfers van geen enkele speaker lezen. Misschien geeft hun software ze niet.
# The first line when the person stopped it before the second look.
nerds-verdict-stopped = Gestopt voor de tweede meting, dus er zijn geen cijfers.
# { $seconds } is a whole number: how many seconds were between the two looks.
nerds-window = { $seconds ->
    [one] We hebben twee keer gemeten, met één seconde ertussen.
   *[other] We hebben twee keer gemeten, met { $seconds } seconden ertussen.
  }
# Said under the first line, so nobody takes the numbers for more than they are.
nerds-note = Dit zijn de cijfers die de speakers zelf bijhouden. Ze laten fouten op de netwerkverbinding zien. Ze bewijzen niet dat het geluid nooit wegvalt.
# Names one speaker. { $room } is a room name, { $role } is a job like Main speaker or Sub, { $model } is a model name.
nerds-label = { $room }: { $role } ({ $model })
# Names one speaker that does not say its model.
nerds-label-no-model = { $room }: { $role }
# Under a speaker's name when it gave no numbers.
nerds-no-numbers = Deze speaker geeft deze cijfers niet, of hij antwoordde niet.
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-station = Verbinding: op je wifi, kanaal { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-satellite = Verbinding: gekoppeld aan de hoofdspeaker van de thuisbioscoop, kanaal { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-other = Verbinding: wifi, kanaal { $channel }
# { $channel } is a whole number, a Wi-Fi channel.
nerds-link-own = Tweede verbinding: kanaal { $channel }
# { $level } is a whole number in dBm, below zero.
nerds-noise = Ruis: { $level } dBm
# { $inbound } and { $outbound } are megabits per second with two decimals. { $pin } and { $pout } are whole numbers of packets per second.
nerds-traffic = Verkeer: { $inbound } Mbit/s binnen en { $outbound } Mbit/s eruit, { $pin } pakketjes per seconde binnen en { $pout } eruit
# Said when a speaker counted no errors and no dropped packets.
nerds-losses-none = Fouten en verlies: geen
# Said when a speaker gives its traffic and no usable count of errors and dropped packets.
nerds-losses-not-counted = Fouten en verlies: deze speaker geeft geen betrouwbare telling
# { $errors } and { $dropped } are whole numbers that came between the two looks.
nerds-losses = Fouten en verlies: { $errors ->
    [one] { $errors } fout
   *[other] { $errors } fouten
  } en { $dropped } weggegooid
# { $count } is a whole number of signals the radio heard and could not make out.
nerds-phy = Verminkte signalen: { $count }
# The totals since the speaker started counting. { $inbound } and { $outbound } are gigabytes with one decimal, { $errors } and { $dropped } whole numbers.
nerds-totals = Sinds het begin van de telling: { $inbound } GB binnen en { $outbound } GB eruit, fouten: { $errors }, weggegooid: { $dropped }
# The same line for a speaker that gives no reliable count of errors and dropped packets, and has none to show. { $inbound } and { $outbound } are gigabytes with one decimal.
nerds-totals-traffic = Sinds het begin van de telling: { $inbound } GB binnen en { $outbound } GB eruit
# Said when a speaker's counters went down between the two looks.
nerds-restarted = Deze speaker begon tijdens het meten opnieuw te tellen, dus een deel van de cijfers ontbreekt. Meet nog een keer.
# { $heard } of { $asked } answers came. { $low }, { $mid } and { $high } are whole milliseconds.
nerds-answers = Antwoorden: { $heard } van { $asked } kwamen binnen; snelste { $low } ms, middelste { $mid } ms, langzaamste { $high } ms
# { $asked } is a whole number of questions.
nerds-answers-none = Antwoorden: geen van { $asked } kwam binnen
# { $state } is one of the fixed keys is-on (a Trueplay tuning, and it is on), is-off (there is one, but it is off) or is-unavailable (it says there is none it can use, which is not proof that it has none).
nerds-tuning = Trueplay-afstemming: { $state ->
    [is-on] aan
    [is-off] er is er een, maar die staat uit
   *[is-unavailable] geen die hij kan gebruiken
  }
# Said once for a set of speakers where some have a Trueplay tuning and others say there is none they can use. { $room } is a room name. { $list } is a list of those others, each named by room, job and model. { $count } is how many they are.
nerds-tuning-mixed = { $count ->
    [one] { $list } zegt dat hij geen Trueplay-afstemming heeft die hij kan gebruiken, een andere speaker van { $room } heeft er wel een.
   *[other] { $list } zeggen dat ze geen Trueplay-afstemming hebben die ze kunnen gebruiken, een andere speaker van { $room } heeft er wel een.
  } Trueplay gaat dan misschien niet aan voor de hele set. Bij één set bleef de soundbar dit zeggen tot elke speaker een afstemming had. Je kamer opnieuw afstemmen in de Sonos-app kan helpen.
# The heading above the short list at the end that explains the numbers.
nerds-legend-title = Wat de cijfers betekenen
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-channel = Kanaal: het stukje radioband waarop de speaker praat. Sommige speakers noemen een tweede kanaal, voor een verbinding van henzelf.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-noise = Ruis: de achtergrondruis op de radio. Lager is beter: -95 is stiller dan -80. Sommige speakers geven steeds hetzelfde getal, dus hecht er niet te veel waarde aan.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-losses = Fouten en verlies: pakketjes die beschadigd aankwamen of weggegooid zijn.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-phy = Verminkte signalen: wat de radio hoorde en niet kon verstaan. Dat kan andere wifi in de buurt zijn. Op zichzelf is het geen storing, dus het telt niet als fout.
# A line of that list. The words before the colon are the ones used in the report.
nerds-legend-answers = Antwoorden: hoe lang de speaker over een kleine vraag vanaf hier doet. De wifi van dit apparaat zit in die tijd.
# The heading above the numbers of the phone's own microphones, at the end of the stats on a phone.
nerds-mics-title = De microfoons van deze telefoon
# Said under the heading of the microphones: where the numbers come from.
nerds-mics-note = Deze getallen komen van de maker van de telefoon. Het kunnen gemiddelden zijn, niet gemeten aan die van jou. Er wordt niets opgenomen om ze te lezen.
# Said when the phone gives no microphone numbers at all.
nerds-mics-none = Deze telefoon vertelt apps niet hoe zijn microfoons horen.
# { $number } counts the microphones from 1. { $place } is where it sits: phone, outside (a headset or a loose microphone) or other (the phone doesn't say).
nerds-mic-title = { $place ->
    [phone] Microfoon { $number }, in de telefoon
    [outside] Microfoon { $number }, aangesloten of draadloos
   *[other] Microfoon { $number }
}
# { $level } is a number like -37.0. dBFS counts down from the loudest a recording can hold.
nerds-mic-sensitivity = Gevoeligheid: een toon van 1000 Hz op 94 dB geeft { $level } dBFS
# { $level } is a number like 28.5.
nerds-mic-quietest = Zachtste geluid dat hij hoort: { $level } dB
# { $level } is a number like 120.0.
nerds-mic-loudest = Hardste geluid dat hij aankan: { $level } dB
# { $points } is a list of tones, each made with nerds-mic-point.
nerds-mic-curve = Curve: { $points }
# { $tone } is a whole number like 1000. { $level } is a number like -1.5.
nerds-mic-point = { $tone } Hz { $level } dB
# Said under one microphone for which the phone gave no number.
nerds-mic-nothing = De telefoon heeft geen getallen voor deze microfoon.
# Said once under the microphones, when one of them has a sensitivity.
nerds-mics-legend-level = dBFS: hoe hard het in een opname komt. 0 is het hardste wat in een opname past, dus -26 is gevoeliger dan -37.
# Said once under the microphones, when one of them has a curve.
nerds-mics-legend-curve = Curve: hoe hij lage en hoge tonen hoort. Een hoger getal betekent dat hij die toon harder hoort.
# { $command } is a command to type. Keep it exactly as it is.
nerds-no-room = We konden de speakers van deze kamer niet lezen. Zorg dat ze aanstaan en op hetzelfde netwerk zitten als deze computer en probeer het opnieuw. Voer { $command } uit om te zien wat we kunnen vinden.
# { $seconds } is a whole number of seconds. Said on stderr before the two looks.
cli-nerds-working = De speakers worden { $seconds } seconden bekeken. Ctrl-C stopt het. Er wordt alleen gelezen en er komt geen geluid.
# The button on Check my system that shows the network numbers of the speakers.
window-check-nerds = Statistieken voor nerds
# Shown while the two looks are taken.
window-check-nerds-working = De speakers worden bekeken. Dit duurt ongeveer tien seconden.
# Shown when the stats could not be made.
window-check-nerds-failed = We konden de statistieken niet ophalen. Zorg dat de speakers aanstaan en op hetzelfde netwerk zitten en probeer het opnieuw.
# { $max } is a whole number of kilobytes.
own-file-too-big = Dit afstemmingsbestand is te groot. Het mag hoogstens { $max } KB zijn. Maak het kleiner en probeer het opnieuw.
# { $line } is a line number.
own-line-name-twice = Regel { $line }: de naam staat twee keer. Laat één regel "name" staan.
# { $line } is a line number.
own-line-name-empty = Regel { $line }: de naam is leeg. Schrijf een naam na "name", bijvoorbeeld: name Avond
# { $line } is a line number. { $max } is a whole number of characters.
own-line-name-long = Regel { $line }: de naam is te lang. Hij mag hoogstens { $max } tekens hebben.
# { $line } is a line number. { $count } is how many words the line has. The line should have five.
own-line-fields = Regel { $line }: een filterregel heeft vijf woorden: kanaal, soort, frequentie, dB en Q, bijvoorbeeld: L peak 125 -1.5 1.4. Deze regel heeft er { $count }.
# { $line } is a line number. { $word } is what the file says. { $names } is a list of the channel names.
own-line-channel = Regel { $line }: "{ $word }" is geen kanaal. Gebruik er een van { $names }.
# { $line } is a line number. { $word } is what the file says. { $kinds } is a list of the filter types.
own-line-kind = Regel { $line }: "{ $word }" is geen filtersoort. Gebruik er een van { $kinds }.
# { $line } is a line number. { $channel } is a channel name like L. { $max } is a whole number.
own-line-too-many = Regel { $line }: kanaal { $channel } heeft meer dan { $max } filters. Haal er een paar weg.
# { $field } is hz, db or q. Said in the middle of a line error.
own-field = { $field ->
    [hz] de frequentie
    [db] de dB-waarde
   *[q] de Q-waarde
  }
# { $line } is a line number. { $field } is made with own-field. { $word } is what the file says.
own-line-number = Regel { $line }: { $field } is "{ $word }", en dat is geen gewoon getal. Schrijf cijfers met een punt, zoals 125 of -1.5.
# { $line } is a line number. { $field } is made with own-field. { $word } is what the file says. { $min } and { $max } are numbers.
own-line-range = Regel { $line }: { $field } is "{ $word }", en dat valt buiten het bereik. Gebruik een getal van { $min } tot { $max }.
# { $channel } is a number the speakers do not use.
own-bad-channel-number = Kanaalnummer { $channel } wordt niet door de speakers gebruikt.
# { $channel } is a channel name like L. { $count } and { $max } are whole numbers.
own-too-many = Kanaal { $channel } heeft { $count } filters. Een kanaal neemt er hoogstens { $max }.
# { $channel } is a channel name like L. The others are the numbers of the filter.
own-filter-range = Een filter op kanaal { $channel } (frequentie { $hz }, dB { $db }, Q { $q }) is geen bruikbaar getal. Controleer het bestand.
# { $channel } is a channel name like L. { $hz } is a frequency.
own-unstable = Het filter op { $hz } Hz van kanaal { $channel } zou niet stabiel zijn. Pas de getallen aan.
# { $channel } is a channel name like L. { $db } is the loudest the filters make it, in dB. { $max } is the most allowed.
own-boost = De filters op kanaal { $channel } maken het op het hoogst { $db } dB luider dan het is. Meer dan { $max } dB mag niet, want de speaker kan gaan vervormen. Verlaag de versterking of verlaag elders.
own-wire-shape = De afstemming past niet in het bericht dat de speakers aannemen. Er is niets verstuurd.
# { $size } and { $max } are whole numbers of bytes.
own-wire-too-big = Het bericht aan de speakers zou { $size } bytes zijn. Meer dan { $max } nemen ze niet aan. Gebruik minder filters. Er is niets verstuurd.
own-wire-garbled = Een speaker gaf een antwoord dat we niet konden lezen.
own-line-not-home = Deze speaker zit niet op je thuisnetwerk, dus hij wordt niet aangeroepen.
own-line-no-answer = De speaker antwoordde niet op tijd. Controleer of hij aanstaat en op hetzelfde netwerk zit en probeer het opnieuw.
# { $status } is a number like 404.
own-line-http = De speaker zei nee (code { $status }).
own-line-too-big = Het antwoord van de speaker was groter dan we lezen, dus het is weggegooid.
own-line-said-error = De speaker zei dat hij het niet kon.
# { $status } is a number the speaker gave.
own-line-status = De speaker nam het niet aan (status { $status }).
# { $folder } is a folder name. { $number } is a line number.
own-store-bad-line = Het overzicht van afstemmingen in { $folder } is beschadigd bij regel { $number }. Het blijft zoals het is. Verplaats het bestand om een nieuw overzicht te beginnen.
# { $folder } is a folder name.
own-store-newer = Het overzicht van afstemmingen in { $folder } komt van een nieuwere sonostune. Het blijft zoals het is. Werk sonostune bij om het te gebruiken.
# { $folder } is a folder name. { $why } is the reason.
own-store-cant-read = Het overzicht van afstemmingen in { $folder } kon niet worden gelezen: { $why }.
own-store-too-big = Het overzicht van afstemmingen is te groot om te bewaren. Er wordt niets meer bewaard.
own-refuse-pair = Deze kamer is een stereopaar. Een afstemming naar een paar sturen kan niet. Er is niets veranderd.
own-refuse-part = Deze speaker is maar een deel van een kamer (een sub, een surround of de tweede helft van een paar). Gebruik de hoofdspeaker van de kamer. Er is niets veranderd.
own-refuse-unknown = We konden niet zien welke speakers bij deze kamer horen, dus er is niets verstuurd. Er is niets veranderd.
# { $why } is the reason.
own-layout-failed = We konden niet lezen welke speakers bij deze kamer horen: { $why }. Er is niets veranderd.
# { $channel } is a channel name like SUB.
own-channel-missing = De afstemming heeft filters voor { $channel }, maar geen enkele speaker in deze kamer heeft dat kanaal. Er is niets veranderd.
# { $number } is a whole number.
own-no-such-number = Er is geen afstemming met nummer { $number } voor deze kamer. Draai { $command } om de nummers te zien.
# { $speaker } is a role like the sub. { $why } is the reason.
own-config-failed = We konden { $speaker } niet naar zijn kanalen vragen: { $why }. Er is niets veranderd.
# { $speaker } is a role like the sub.
own-config-mismatch = { $speaker } beschreef zijn kanalen op een manier die we niet verwachten. Er is niets veranderd.
# { $why } is the reason.
own-rears-unreadable = We konden eerst de afstand van de achterspeakers niet lezen: { $why }. Er is niets veranderd.
# { $why } is the reason.
own-record-first = We konden niet opschrijven wat we gaan doen ({ $why }), dus we zijn niet begonnen. Er is niets veranderd.
# { $name } is the name of the tuning. { $number } is its number. { $speakers } is a list of speakers.
own-sent = "{ $name }" (nummer { $number }) is naar { $speakers } gestuurd. Trueplay staat ermee aan.
own-record-not-saved = We konden niet opschrijven dat dit is gestuurd, dus `tuning list` laat het misschien niet zien.
own-left-unchanged = Er is niets naar de speakers geschreven. Ze hebben wat ze hadden.
# { $number } is the number of the tuning that was on before.
own-left-previous = De afstemming die eerst aanstond (nummer { $number }) is opnieuw gestuurd, dus de speakers zijn zoals ze waren.
own-left-nothing = De afstemming is van elke speaker gehaald en ze zeiden dat ook. De Trueplay-afstemming die er was is weg: draai Trueplay in de Sonos-app voor een nieuwe.
# { $speakers } is a list of speakers. { $command } is a command to type. Keep it exactly as it is.
own-left-unsure = We weten niet zeker of de afstemming weg is van { $speakers }. Draai { $command } om het opnieuw te proberen.
own-resend-failed = De afstemming van eerst opnieuw sturen lukte ook niet, dus is die in plaats daarvan weggehaald.
own-rears-restored = De afstand van de achterspeakers is teruggezet zoals hij was.
# { $commands } is a list of commands to type. Keep them exactly as they are.
own-rears-lost = We konden de afstand van de achterspeakers niet terugzetten. Zet hem opnieuw met { $commands }.
own-bug = Er ging iets mis in sonostune. De speakers worden eerst in orde gebracht.
own-bug-twice = Er ging iets mis in sonostune, en nog een keer toen het de speakers in orde bracht.
own-stopped = Gestopt voordat het klaar was.
# { $why } is the reason.
own-step-switch = Trueplay kon niet worden omgezet: { $why }.
# { $speaker } is a role like the sub. { $why } is the reason.
own-step-apply = { $speaker } nam de afstemming niet aan: { $why }.
# { $speakers } is a list of speakers.
own-step-not-on = { $speakers } meldde niet op tijd dat Trueplay met de nieuwe afstemming aanstaat.
own-removed = De afstemming is van elke speaker gehaald en ze zeiden dat ook. De Trueplay-afstemming die er was is weg: draai Trueplay in de Sonos-app voor een nieuwe.
# { $speakers } is a list of speakers. { $command } is a command to type. Keep it exactly as it is.
own-remove-unsure = We weten niet zeker of de afstemming weg is van { $speakers }. Draai { $command } om het opnieuw te proberen.
# { $done } of { $of } are whole numbers.
own-remove-count = { $done } van { $of } speakers zeiden dat ze het hadden gewist.
# { $room } is a room name. { $command } is a command to type.
own-list-none-in-room = Er is nog geen afstemming van ons naar { $room } gestuurd. Probeer { $command }.
# { $command } is a command to type.
own-list-empty = Er is nog geen afstemming van ons gestuurd. Probeer { $command }.
# { $room } is a room name.
own-list-room = { $room }
# { $number } is the number, { $name } the name and { $when } the date and time of the tuning on the speakers.
own-list-on-ours = Nu op de speakers: nummer { $number }, "{ $name }", gestuurd op { $when }.
own-list-on-nothing = Nu op de speakers: geen afstemming.
own-list-on-unknown = Nu op de speakers: dat weten we niet. Het kan een Trueplay-afstemming uit de Sonos-app zijn.
# { $number } is the number of the tuning. { $when } is a date and time. { $command } is a command to type.
own-list-pending-send = Een verzending van nummer { $number } van { $when } is niet afgemaakt. De speakers kunnen iets anders hebben dan de regel hierboven zegt. Draai { $command } om schoon te beginnen.
# { $when } is a date and time. { $command } is a command to type.
own-list-pending-remove = Een verwijdering van { $when } is niet afgemaakt. Draai { $command } om het af te maken.
# { $number } is the number, { $name } the name, { $when } the date and time it was kept, { $channels } a list of channel names and { $count } how many filters it has.
own-list-item = Nummer { $number }: "{ $name }", bewaard op { $when }, { $channels }, { $count ->
    [one] { $count } filter
   *[other] { $count } filters
  }
own-list-nothing-kept = Er is geen afstemming bewaard voor deze kamer.
# { $file } is a file name. { $why } is the reason.
own-cli-cant-read = We konden { $file } niet lezen: { $why }. Controleer de naam en probeer het opnieuw.
own-cli-not-text = het is geen tekstbestand
own-cli-stopping = Stoppen. De speakers worden eerst in orde gebracht, dus wacht even.
own-cli-still-going = We brengen de speakers nog in orde. Dat kan niet worden afgebroken. Wacht even.
# { $why } is the reason.
own-cli-no-ctrlc = We konden niet op Ctrl-C letten ({ $why }), dus er is niets veranderd.
# { $command } is a command to type.
own-cli-file-or-number = Geef een bestand of een nummer, bijvoorbeeld: { $command }
# { $room } is a room name. { $number } is the number and { $name } the name of the tuning of ours that is on now.
own-warn-replaces-ours = Dit vervangt de afstemming op { $room }: nummer { $number }, "{ $name }". Die blijft bewaard, dus je kunt hem opnieuw sturen. Trueplay in de Sonos-app overschrijft hem. Dit is experimenteel.
# { $room } is a room name.
own-warn-replaces-other = Dit vervangt de Trueplay-afstemming op { $room }, als er een is. Die afstemming kan niet worden teruggelezen, dus hij is weg. Draai Trueplay in de Sonos-app voor een nieuwe. Dit is experimenteel.
# { $room } is a room name. { $number } is the number and { $name } the name of the tuning of ours that is on now.
own-warn-removes-ours = Dit haalt de afstemming van { $room } af: nummer { $number }, "{ $name }". Die blijft bewaard, dus je kunt hem opnieuw sturen. De speakers hebben dan geen afstemming tot je er een stuurt of Trueplay in de Sonos-app draait.
# { $room } is a room name.
own-warn-removes-other = Dit haalt elke afstemming van { $room } af, ook een Trueplay-afstemming uit de Sonos-app. Die afstemming kan niet worden teruggelezen, dus hij is weg. Draai Trueplay in de Sonos-app voor een nieuwe.
# { $name } is the name of the tuning.
own-ask-send = "{ $name }" sturen? [y/N]
own-ask-remove = De afstemming eraf halen? [y/N]
own-cancelled = Geannuleerd. Er is niets veranderd.
# { $room } is a room name.
own-cli-sending = Sturen naar { $room }. Dit duurt meestal minder dan een minuut. Als een speaker niet antwoordt kan het enkele minuten duren. Ctrl-C stopt het en brengt de speakers in orde.
# { $room } is a room name.
own-cli-removing = De afstemming van { $room } afhalen. Dit duurt meestal minder dan een minuut. Als een speaker niet antwoordt kan het enkele minuten duren.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unsure-all = Elke speaker nam de opdracht aan om de afstemming te verwijderen, maar de kamer meldde niet dat er nu geen is. We weten niet zeker of hij weg is. Draai { $command } om het opnieuw te proberen.
# { $command } is a command to type. Keep it exactly as it is.
own-left-bug = Er ging iets mis in sonostune toen het de speakers in orde bracht, dus we weten niet wat er nu op de speakers staat. Draai { $command } om de afstemming van elke speaker te halen.
# { $command } is a command to type. Keep it exactly as it is.
own-remove-unsure-all = Elke speaker nam de opdracht aan om de afstemming te verwijderen, maar de kamer meldde niet dat er nu geen is. We weten niet zeker of hij weg is. Draai { $command } om het opnieuw te proberen.
# { $command } is a command to type. Keep it exactly as it is.
own-remove-bug = Er ging iets mis in sonostune tijdens het verwijderen, dus we weten niet wat er nu op de speakers staat. Draai { $command } nog een keer om het af te maken.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unchanged-off = Er is niets naar de speakers geschreven, maar Trueplay is uitgezet en we konden het niet weer aanzetten. Het staat misschien uit. Draai { $command } om het aan te zetten.
# { $command } is a command to type. Keep it exactly as it is.
own-left-unchanged-unknown = Er is niets naar de speakers geschreven. De speaker meldde niet of Trueplay eerst aanstond, en de verzending kan het hebben uitgezet. We hebben het niet weer aangezet. Als het nu uit is en eerst aanstond, draai dan { $command }.
own-cli-remove-stopping = Ctrl-C stopt een verwijdering niet halverwege, want dan blijven de speakers in de war achter. Het wordt eerst afgemaakt. Wacht even.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-on = Trueplay staat nu aan, en stond eerst uit. Om het uit te zetten, draai { $command }.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-on-unknown = Trueplay staat nu aan. De speaker meldde niet of het eerst aanstond. Stond het uit, draai dan { $command } om het uit te zetten.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-off = Trueplay staat nu uit, en stond eerst aan. Om het aan te zetten, draai { $command }.
# { $command } is a command to type. Keep it exactly as it is.
own-trueplay-now-off-unknown = Trueplay staat nu uit. De speaker meldde niet of het eerst aanstond. Stond het aan, draai dan { $command } om het aan te zetten.
# { $on } and { $off } are commands to type. Keep them exactly as they are.
own-trueplay-unsure = We konden niet zien waar Trueplay nu op staat. Om het te zetten zoals je het wilt, draai { $on } of { $off }.
# { $why } is the reason the record could not be read, as a sentence.
own-record-unread = We konden het overzicht van afstemmingen niet lezen, dus de verwijdering gaat door zonder en het overzicht blijft zoals het is. { $why }
