package nl.itsrene.tune;

import android.media.AudioManager;
import android.media.session.PlaybackState;

/**
 * What the media session and its notification are told, made from {@link NowStatus}. No Android objects are made
 * here (only numbers read from Android's own classes), so a plain JVM test can run it.
 */
final class MediaMap {
    private MediaMap() {}

    /**
     * Which way the system's volume control moves the speaker: 1 for up, -1 for down, 0 for the rest (a change
     * that adds nothing, a mute, a toggle, anything new). The numbers are the ones the Rust side reads.
     */
    static int direction(int adjust) {
        switch (adjust) {
            case AudioManager.ADJUST_RAISE:
                return 1;
            case AudioManager.ADJUST_LOWER:
                return -1;
            default:
                return 0;
        }
    }

    /** The session's state: what the speaker says it is doing. A problem is an error, anything unknown is stopped. */
    static int playbackState(NowStatus s) {
        if (s.failed) {
            return PlaybackState.STATE_ERROR;
        }
        switch (s.state) {
            case "playing":
                return PlaybackState.STATE_PLAYING;
            case "paused":
                return PlaybackState.STATE_PAUSED;
            case "starting":
                return PlaybackState.STATE_BUFFERING;
            default:
                return PlaybackState.STATE_STOPPED;
        }
    }

    /**
     * The buttons the session offers (bits of {@link PlaybackState}). Only what the speaker says it can do: the TV
     * input has none of play, next and previous, and then there are none. Stop (end this notification) is always there.
     */
    static long actions(NowStatus s) {
        long actions = PlaybackState.ACTION_STOP;
        if (s.failed) {
            return actions;
        }
        if (s.canPause) {
            actions |= PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE;
        }
        if (s.canNext) {
            actions |= PlaybackState.ACTION_SKIP_TO_NEXT;
        }
        if (s.canPrevious) {
            actions |= PlaybackState.ACTION_SKIP_TO_PREVIOUS;
        }
        return actions;
    }

    /**
     * Does the session take the phone's volume keys? Only while the speaker plays and the notification may be shown: when it is
     * paused or idle the keys are the phone's own, and without the notification permission nobody sees that they are taken.
     */
    static boolean remoteVolume(NowStatus s, boolean mayNotify) {
        return mayNotify && s.playing();
    }

    /** Is the session active (found by media keys and the lock screen)? Not without the notification permission. */
    static boolean sessionActive(boolean mayNotify) {
        return mayNotify;
    }

    /** How many buttons come before Stop in the notification: previous, play or pause, next, in that order. The shade's small view shows them all. */
    static int transportButtons(NowStatus s) {
        if (s.failed) {
            return 0;
        }
        return (s.canPrevious ? 1 : 0) + (s.canPause ? 1 : 0) + (s.canNext ? 1 : 0);
    }
}
