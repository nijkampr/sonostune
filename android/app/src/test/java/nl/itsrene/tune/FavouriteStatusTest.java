package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** What the widget and the tile show, from the JSON the command line gives with --json. A plain JVM test. */
public class FavouriteStatusTest {
    private static String now(String source, String state, String title, boolean pause) {
        return "{\"version\":1,\"room\":\"Living room\",\"address\":\"192.168.1.20\",\"source\":\"" + source + "\",\"state\":\"" + state + "\","
                + "\"title\":" + (title == null ? "null" : "\"" + title + "\"") + ",\"artist\":" + (title == null ? "null" : "\"The Band\"") + ",\"album\":null,\"position_s\":null,\"duration_s\":null,"
                + "\"controls\":{\"pause\":" + pause + ",\"next\":false,\"previous\":false,\"seek\":false},\"art\":null}";
    }

    private static String status(String night, String speech) {
        return "{\"version\":1,\"room\":\"Living room\",\"volume\":12,\"night_sound\":" + night + ",\"speech_enhancement\":" + speech + "}";
    }

    private static final String SPOTIFY = now("spotify", "playing", "Tom & Jerry", true);
    private static final String PAUSED = now("spotify", "paused", "Tom & Jerry", false);
    private static final String TV = now("tv", "playing", null, false);
    private static final String NO_ROOM = "{\"version\":1,\"error\":{\"message\":\"No room picked yet.\",\"what_to_do\":\"Open sonostune once and pick a room, then try again.\",\"code\":\"no_speaker\"}}";
    private static final String DONE = "{\"version\":1,\"ok\":true,\"message\":\"volume -> 14\"}";

    @Test
    public void aPlayingTrackShowsRoomTitleAndArtistWithPauseOnTheButton() {
        FavouriteStatus s = FavouriteStatus.from(SPOTIFY, null);
        assertEquals("Living room", s.room);
        assertEquals("Tom & Jerry", s.title);
        assertEquals("The Band, playing", s.text);
        assertTrue(s.playing);
        assertTrue(s.showToggle);
        assertFalse(s.showSound);
        assertFalse(s.failed);
    }

    @Test
    public void aPausedTrackStillHasTheButtonAndItIsNotPlaying() {
        FavouriteStatus s = FavouriteStatus.from(PAUSED, null);
        assertFalse(s.playing);
        assertTrue("the button says play", s.showToggle);
    }

    @Test
    public void sourcesWithoutAPlayButtonHideIt() {
        for (String source : new String[] {"tv", "line_in", "nothing", "other_room"}) {
            FavouriteStatus s = FavouriteStatus.from(now(source, "paused", null, false), null);
            assertFalse(source, s.showToggle);
        }
        assertTrue(FavouriteStatus.from(now("radio", "stopped", "Station", false), null).showToggle);
    }

    @Test
    public void theSwitchesShowOnlyWhenTheRoomPlaysTheTvAndTheStatusHasThem() {
        assertTrue(FavouriteStatus.wantsSound(TV));
        assertFalse(FavouriteStatus.wantsSound(SPOTIFY));
        assertFalse(FavouriteStatus.wantsSound(NO_ROOM));
        assertFalse(FavouriteStatus.wantsSound("not json"));
        assertFalse(FavouriteStatus.wantsSound(null));
        FavouriteStatus s = FavouriteStatus.from(TV, status("true", "\"high\""));
        assertTrue(s.showSound);
        assertTrue(s.night);
        assertTrue(s.speech);
        s = FavouriteStatus.from(TV, status("false", "\"off\""));
        assertTrue(s.showSound);
        assertFalse(s.night);
        assertFalse(s.speech);
        assertFalse("the TV has no play button", s.showToggle);
    }

    @Test
    public void aRoomWithoutATvInputHasNoSwitchesEvenIfTheStatusIsThere() {
        // status gives null for night_sound and speech_enhancement when the speaker has no TV input
        assertFalse(FavouriteStatus.from(TV, status("null", "null")).showSound);
        assertFalse(FavouriteStatus.from(TV, null).showSound);
        assertFalse(FavouriteStatus.from(TV, "{\"version\":1,\"error\":{\"message\":\"x\",\"what_to_do\":\"y\"}}").showSound);
        assertFalse(FavouriteStatus.from(TV, "garbage").showSound);
        assertFalse("music never shows them", FavouriteStatus.from(SPOTIFY, status("true", "\"high\"")).showSound);
    }

    @Test
    public void anErrorFromTheLibraryIsShownAsItIsAndTurnsTheTileOff() {
        FavouriteStatus s = FavouriteStatus.from(NO_ROOM, null);
        assertTrue(s.failed);
        assertEquals("No room picked yet.", s.title);
        assertEquals("Open sonostune once and pick a room, then try again.", s.text);
        assertEquals("off, but pressing it opens the app", FavouriteStatus.TILE_INACTIVE, s.tileState());
        assertTrue(FavouriteStatus.from("garbage", null).failed);
        assertTrue(FavouriteStatus.from(null, null).failed);
        assertTrue(FavouriteStatus.unreadable().failed);
    }

    @Test
    public void theButtonSendsTheWordOnItsLabelFromTheStateItWasDrawnFrom() {
        assertEquals("pause", FavouriteStatus.from(SPOTIFY, null).playWord());
        assertEquals("play", FavouriteStatus.from(PAUSED, null).playWord());
        assertEquals("play", FavouriteStatus.from(now("radio", "stopped", "Station", false), null).playWord());
        // a state that was drawn before someone paused the room still sends pause: the library then sends nothing
        FavouriteStatus drawn = FavouriteStatus.from(SPOTIFY, null);
        assertEquals("pause", drawn.after("{\"version\":1,\"ok\":true,\"message\":\"It is not playing, so nothing was paused.\"}").playWord());
    }

    @Test
    public void onlyNoRoomAndAnotherRoomSendThePersonToTheApp() {
        assertTrue("no room yet", FavouriteStatus.from(NO_ROOM, null).opensApp);
        String unreachable = "{\"version\":1,\"error\":{\"message\":\"Couldn't reach the speaker.\",\"what_to_do\":\"Check that it is on, then try again.\",\"code\":\"failed\"}}";
        FavouriteStatus s = FavouriteStatus.from(unreachable, null);
        assertTrue(s.failed);
        assertFalse("a speaker that does not answer is worth another try", s.opensApp);
        assertEquals("the tile is off and a press reads again", FavouriteStatus.TILE_INACTIVE, s.tileState());
        String upnpOff = "{\"version\":1,\"error\":{\"message\":\"UPnP is off.\",\"what_to_do\":\"Switch it on in the Sonos app.\",\"code\":\"upnp_off\"}}";
        assertFalse(FavouriteStatus.from(upnpOff, null).opensApp);
        assertFalse("an error without a code", FavouriteStatus.from("{\"version\":1,\"error\":{\"message\":\"x\",\"what_to_do\":\"y\"}}", null).opensApp);
        assertFalse(FavouriteStatus.from("garbage", null).opensApp);
        assertFalse(FavouriteStatus.from(SPOTIFY, null).opensApp);
        // and it is kept when a tap's own answer is added
        assertTrue(FavouriteStatus.from(NO_ROOM, null).after(DONE).opensApp);
    }

    @Test
    public void theSwitchesSendTheWordOnTheirLabelFromTheStateTheyWereDrawnFrom() {
        FavouriteStatus off = FavouriteStatus.from(TV, status("false", "\"off\""));
        assertEquals("night_on", off.nightWord());
        assertEquals("speech_on", off.speechWord());
        FavouriteStatus on = FavouriteStatus.from(TV, status("true", "\"high\""));
        assertEquals("night_off", on.nightWord());
        assertEquals("speech_off", on.speechWord());
        assertEquals("speech_off", FavouriteStatus.from(TV, status("false", "\"low\"")).speechWord());
    }

    @Test
    public void aPressIsDrawnFromItsAnswerWithNoSecondRead() {
        FavouriteStatus playing = FavouriteStatus.from(SPOTIFY, null);
        FavouriteStatus paused = playing.afterPress("pause", "{\"version\":1,\"ok\":true,\"message\":\"paused Living room\"}");
        assertFalse(paused.playing);
        assertEquals("paused Living room", paused.text);
        assertEquals(FavouriteStatus.TILE_INACTIVE, paused.tileState());
        assertEquals("play", paused.playWord());
        assertEquals("the next press goes the other way", "pause", paused.afterPress("play", DONE).playWord());
        assertTrue(paused.afterPress("play", DONE).playing);
        // the room was in that state already: the answer is ok too, and the card shows that state
        FavouriteStatus already = FavouriteStatus.from(PAUSED, null).afterPress("pause", "{\"version\":1,\"ok\":true,\"message\":\"It is not playing, so nothing was paused.\"}");
        assertFalse(already.playing);
        assertEquals("It is not playing, so nothing was paused.", already.text);
        // an error changes no state: the card stays as it was, with the error's words
        String refused = "{\"version\":1,\"error\":{\"message\":\"Couldn't read the group's lead, so nothing was sent.\",\"what_to_do\":\"Try again.\",\"code\":\"failed\"}}";
        FavouriteStatus kept = playing.afterPress("pause", refused);
        assertTrue(kept.playing);
        assertTrue(kept.text.contains("group's lead"));
        assertFalse(kept.failed);
        assertTrue("garbage changes nothing", playing.afterPress("pause", "garbage").playing);
        assertTrue(playing.afterPress("pause", null).playing);
    }

    @Test
    public void theTileFollowsTheState() {
        assertEquals(FavouriteStatus.TILE_ACTIVE, FavouriteStatus.from(SPOTIFY, null).tileState());
        assertEquals(FavouriteStatus.TILE_INACTIVE, FavouriteStatus.from(PAUSED, null).tileState());
        assertEquals("nothing to press on the TV", FavouriteStatus.TILE_UNAVAILABLE, FavouriteStatus.from(TV, null).tileState());
    }

    @Test
    public void whatATapSaidGoesUnderTheTitleAndTheStateStaysTheFreshOne() {
        FavouriteStatus s = FavouriteStatus.from(SPOTIFY, null).after(DONE);
        assertEquals("Tom & Jerry", s.title);
        assertEquals("volume -> 14", s.text);
        assertTrue(s.playing);
        assertFalse(s.failed);
    }

    @Test
    public void aRefusedTapSaysWhatWentWrongAndWhatToDoAndKeepsTheButtons() {
        String refused = "{\"version\":1,\"error\":{\"message\":\"The TV input has no pause button.\",\"what_to_do\":\"Use the TV remote.\",\"code\":\"speaker_said_no\"}}";
        FavouriteStatus s = FavouriteStatus.from(TV, status("false", "\"off\"")).after(refused);
        assertEquals("The TV input has no pause button. Use the TV remote.", s.text);
        assertFalse("the speaker is fine, only the tap was refused", s.failed);
        assertTrue(s.showSound);
        assertEquals(NowStatus.unreadable().text, FavouriteStatus.from(SPOTIFY, null).after("garbage").text);
        assertEquals(NowStatus.unreadable().text, FavouriteStatus.from(SPOTIFY, null).after(null).text);
    }

    @Test
    public void aReadAnswerAfterANowTapChangesNothing() {
        // "now" answers with the state, not with ok: the text stays what the state says
        FavouriteStatus s = FavouriteStatus.from(SPOTIFY, null);
        assertEquals(s.text, s.after(SPOTIFY).text);
    }

    @Test
    public void aBlockedHomeNetworkIsAProblemOnlyTheAppCanFix() {
        FavouriteStatus s = FavouriteStatus.noLocalNetwork();
        assertTrue(s.failed);
        assertTrue("a tap opens the app, where the question is", s.opensApp);
        assertFalse(s.showToggle || s.showSound);
        assertEquals(FavouriteStatus.TILE_INACTIVE, s.tileState());
        assertTrue(s.text.contains("local network"));
        assertEquals("a read after it keeps the same words", NowStatus.noLocalNetwork().title, s.title);
    }
}
