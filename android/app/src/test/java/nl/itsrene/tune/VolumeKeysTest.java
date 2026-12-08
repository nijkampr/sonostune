package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;

import android.view.KeyEvent;

import org.junit.Test;

public class VolumeKeysTest {
    @Test
    public void volumeUpMovesUpAndVolumeDownMovesDown() {
        assertEquals(1, VolumeKeys.direction(KeyEvent.KEYCODE_VOLUME_UP));
        assertEquals(-1, VolumeKeys.direction(KeyEvent.KEYCODE_VOLUME_DOWN));
    }

    @Test
    public void theNumbersAreTheSystemsKeyCodes() {
        // the window only has to get these two right: Android's own numbers for the two keys
        assertEquals(24, KeyEvent.KEYCODE_VOLUME_UP);
        assertEquals(25, KeyEvent.KEYCODE_VOLUME_DOWN);
        assertEquals(1, VolumeKeys.direction(24));
        assertEquals(-1, VolumeKeys.direction(25));
    }

    @Test
    public void everyOtherKeyIsLeftToThePhone() {
        assertEquals(0, VolumeKeys.direction(KeyEvent.KEYCODE_VOLUME_MUTE));
        assertEquals(0, VolumeKeys.direction(KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE));
        assertEquals(0, VolumeKeys.direction(KeyEvent.KEYCODE_BACK));
        assertEquals(0, VolumeKeys.direction(KeyEvent.KEYCODE_UNKNOWN));
        assertEquals(0, VolumeKeys.direction(-1));
    }
}
