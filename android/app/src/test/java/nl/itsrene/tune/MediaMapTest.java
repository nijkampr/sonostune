package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.media.AudioManager;
import android.media.session.PlaybackState;

import org.junit.Test;

/** What the media session is told, on a plain JVM. The JSON is what the command line gives with --json. */
public class MediaMapTest {
    private static final String PLAYING = "{\"version\":1,\"room\":\"Living room\",\"state\":\"playing\",\"title\":\"Tom & Jerry\",\"artist\":\"The Band\","
            + "\"controls\":{\"pause\":true,\"next\":true,\"previous\":true,\"seek\":true}}";
    private static final String TV = "{\"version\":1,\"room\":\"Living room\",\"state\":\"playing\",\"title\":null,\"artist\":null,"
            + "\"controls\":{\"pause\":false,\"next\":false,\"previous\":false,\"seek\":false}}";

    private static NowStatus status(String json) {
        return NowStatus.fromJson(json);
    }

    @Test
    public void theVolumeControlRaisesAndLowersAndNothingElseMovesTheSpeaker() {
        assertEquals(1, MediaMap.direction(AudioManager.ADJUST_RAISE));
        assertEquals(-1, MediaMap.direction(AudioManager.ADJUST_LOWER));
        assertEquals("a change that adds nothing", 0, MediaMap.direction(AudioManager.ADJUST_SAME));
        assertEquals("mute is left alone", 0, MediaMap.direction(AudioManager.ADJUST_MUTE));
        assertEquals(0, MediaMap.direction(AudioManager.ADJUST_UNMUTE));
        assertEquals(0, MediaMap.direction(AudioManager.ADJUST_TOGGLE_MUTE));
        assertEquals(0, MediaMap.direction(99));
        // the numbers the system uses, so a changed constant shows here
        assertEquals(1, AudioManager.ADJUST_RAISE);
        assertEquals(-1, AudioManager.ADJUST_LOWER);
    }

    @Test
    public void theSessionFollowsWhatTheSpeakerSays() {
        assertEquals(PlaybackState.STATE_PLAYING, MediaMap.playbackState(status(PLAYING)));
        assertEquals(PlaybackState.STATE_PAUSED, MediaMap.playbackState(status(PLAYING.replace("playing", "paused"))));
        assertEquals(PlaybackState.STATE_BUFFERING, MediaMap.playbackState(status(PLAYING.replace("playing", "starting"))));
        assertEquals(PlaybackState.STATE_STOPPED, MediaMap.playbackState(status(PLAYING.replace("playing", "stopped"))));
        assertEquals("a word nobody knows is stopped, not playing", PlaybackState.STATE_STOPPED, MediaMap.playbackState(status(PLAYING.replace("playing", "dancing"))));
        assertEquals("before the first answer", PlaybackState.STATE_STOPPED, MediaMap.playbackState(new NowStatus("", "sonostune", "Asking the speaker...", false, false)));
        assertEquals(PlaybackState.STATE_ERROR, MediaMap.playbackState(status("{\"error\":{\"message\":\"No.\",\"what_to_do\":\"Try again.\"}}")));
        assertEquals(PlaybackState.STATE_ERROR, MediaMap.playbackState(NowStatus.unreadable()));
    }

    @Test
    public void aTrackOffersEveryButton() {
        long actions = MediaMap.actions(status(PLAYING));
        for (long bit : new long[] {PlaybackState.ACTION_PLAY, PlaybackState.ACTION_PAUSE, PlaybackState.ACTION_PLAY_PAUSE, PlaybackState.ACTION_SKIP_TO_NEXT, PlaybackState.ACTION_SKIP_TO_PREVIOUS, PlaybackState.ACTION_STOP}) {
            assertTrue("missing " + bit, (actions & bit) != 0);
        }
        assertEquals(3, MediaMap.transportButtons(status(PLAYING)));
    }

    @Test
    public void theTvInputOffersOnlyStopBecauseTheSpeakerHasNoOtherButton() {
        NowStatus tv = status(TV);
        assertEquals(PlaybackState.ACTION_STOP, MediaMap.actions(tv));
        assertEquals(0, MediaMap.transportButtons(tv));
    }

    @Test
    public void eachButtonFollowsItsOwnControl() {
        NowStatus noPrevious = status(PLAYING.replace("\"previous\":true", "\"previous\":false"));
        long actions = MediaMap.actions(noPrevious);
        assertEquals(0, actions & PlaybackState.ACTION_SKIP_TO_PREVIOUS);
        assertTrue((actions & PlaybackState.ACTION_SKIP_TO_NEXT) != 0);
        assertEquals(2, MediaMap.transportButtons(noPrevious));
        NowStatus noNext = status(PLAYING.replace("\"next\":true", "\"next\":false"));
        assertEquals(0, MediaMap.actions(noNext) & PlaybackState.ACTION_SKIP_TO_NEXT);
    }

    @Test
    public void theKeysAreTheSpeakersOnlyWhilePlayingAndAllowedToNotify() {
        NowStatus playing = status(PLAYING);
        assertTrue(MediaMap.remoteVolume(playing, true));
        assertFalse("without the notification permission the keys stay the phone's", MediaMap.remoteVolume(playing, false));
        assertFalse("paused: the phone's own keys", MediaMap.remoteVolume(status(PLAYING.replace("playing", "paused")), true));
        assertFalse("stopped", MediaMap.remoteVolume(status(PLAYING.replace("playing", "stopped")), true));
        assertFalse("starting", MediaMap.remoteVolume(status(PLAYING.replace("playing", "starting")), true));
        assertFalse("a problem", MediaMap.remoteVolume(NowStatus.unreadable(), true));
        assertFalse("before the first answer", MediaMap.remoteVolume(new NowStatus("", "sonostune", "Asking the speaker...", false, false), true));
    }

    @Test
    public void theSessionIsActiveOnlyWithTheNotificationPermission() {
        assertTrue(MediaMap.sessionActive(true));
        assertFalse(MediaMap.sessionActive(false));
    }

    @Test
    public void aProblemOffersOnlyStop() {
        NowStatus bad = NowStatus.unreadable();
        assertEquals(PlaybackState.ACTION_STOP, MediaMap.actions(bad));
        assertEquals(0, MediaMap.transportButtons(bad));
        assertEquals(PlaybackState.ACTION_STOP, MediaMap.actions(NowStatus.noAddress()));
    }
}
