package nl.itsrene.tune;

import android.view.KeyEvent;

/** The phone's volume keys, as the window wants them. */
final class VolumeKeys {
    private VolumeKeys() {}

    /**
     * Which way a key moves the volume: 1 for volume up, -1 for volume down, 0 for any other key (mute and the
     * rest are left to the phone). The numbers are the ones the Rust side reads (android/src/lib.rs, volumeKey).
     */
    static int direction(int keyCode) {
        switch (keyCode) {
            case KeyEvent.KEYCODE_VOLUME_UP:
                return 1;
            case KeyEvent.KEYCODE_VOLUME_DOWN:
                return -1;
            default:
                return 0;
        }
    }
}
