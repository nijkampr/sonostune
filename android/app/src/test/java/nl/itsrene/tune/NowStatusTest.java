package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

/** The parsing and the notification text, on a plain JVM. The JSON is what the command line gives with --json. */
public class NowStatusTest {
    private static final String PLAYING = "{\"version\":1,\"room\":\"Living room\",\"address\":\"192.168.1.20\",\"source\":\"spotify\",\"state\":\"playing\","
            + "\"title\":\"Tom & Jerry\",\"artist\":\"The Band\",\"album\":null,\"position_s\":83,\"duration_s\":296,"
            + "\"controls\":{\"pause\":true,\"next\":true,\"previous\":true,\"seek\":true},\"art\":null}";
    private static final String TV = "{\"version\":1,\"room\":\"Living room\",\"address\":\"192.168.1.20\",\"source\":\"tv\",\"state\":\"playing\","
            + "\"title\":null,\"artist\":null,\"album\":null,\"position_s\":null,\"duration_s\":null,"
            + "\"controls\":{\"pause\":false,\"next\":false,\"previous\":false,\"seek\":false},\"art\":null}";

    @Test
    public void aTrackShowsTitleThenArtistAndState() {
        NowStatus s = NowStatus.fromJson(PLAYING);
        assertEquals("Tom & Jerry", s.title);
        assertEquals("The Band, playing", s.text);
        assertEquals("Living room", s.room);
        assertTrue(s.canPause);
        assertFalse(s.failed);
    }

    @Test
    public void withoutATrackTheRoomIsTheTitleAndThePauseButtonFollowsTheSpeaker() {
        NowStatus s = NowStatus.fromJson(TV);
        assertEquals("Living room", s.title);
        assertEquals("playing", s.text);
        assertFalse("the TV has no pause", s.canPause);
        assertFalse(s.failed);
    }

    @Test
    public void theControlsAndTheTrackAreKeptForTheMediaSession() {
        NowStatus s = NowStatus.fromJson(PLAYING);
        assertEquals("playing", s.state);
        assertEquals("Tom & Jerry", s.track);
        assertEquals("The Band", s.artist);
        assertTrue(s.canNext && s.canPrevious && s.playing());
        NowStatus tv = NowStatus.fromJson(TV);
        assertEquals("", tv.track);
        assertFalse(tv.canNext || tv.canPrevious);
        assertFalse("paused is not playing", NowStatus.fromJson(PLAYING.replace("\"state\":\"playing\"", "\"state\":\"paused\"")).playing());
        assertFalse("an error is not playing", NowStatus.unreadable().playing());
    }

    @Test
    public void anArtistWithoutAStateStillReads() {
        NowStatus s = NowStatus.fromJson(PLAYING.replace("\"state\":\"playing\"", "\"state\":null"));
        assertEquals("The Band", s.text);
    }

    @Test
    public void anErrorShowsTheMessageAndWhatToDo() {
        NowStatus s = NowStatus.fromJson("{\"version\":1,\"error\":{\"message\":\"Couldn't reach the speaker.\",\"what_to_do\":\"Check that it is on.\",\"code\":\"failed\"}}");
        assertEquals("Couldn't reach the speaker.", s.title);
        assertEquals("Check that it is on.", s.text);
        assertTrue(s.failed);
        assertFalse(s.canPause);
    }

    @Test
    public void aDoneAnswerIsNotAFailure() {
        NowStatus s = NowStatus.fromJson("{\"version\":1,\"ok\":true,\"message\":\"paused Living room\"}");
        assertEquals("paused Living room", s.title);
        assertFalse(s.failed);
    }

    @Test
    public void nothingAtAllIsReadAsAProblemNotACrash() {
        for (String bad : new String[] {null, "", "not json", "[1,2]", "{\"version\":1,\"controls\":5}"}) {
            NowStatus s = NowStatus.fromJson(bad);
            assertFalse(bad, s.title.isEmpty());
            assertFalse("never offers Pause on a bad answer: " + bad, s.canPause);
        }
        assertTrue(NowStatus.fromJson("not json").failed);
        assertTrue(NowStatus.fromJson(null).failed);
    }

    @Test
    public void noAddressSaysWhatToDo() {
        NowStatus s = NowStatus.noAddress();
        assertTrue(s.failed);
        assertTrue("it says what to do, with no address to type", s.text.contains("pick a speaker") && !s.text.contains("address"));
    }
}
