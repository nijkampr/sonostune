package nl.itsrene.tune;

/**
 * When the notification asks the speaker again, and when it goes away by itself. No Android classes in here, so a plain
 * JVM test can run it.
 */
final class PlayerRules {
    /** The screen is on and the speaker is playing: the track can change at any moment, so ask this often. */
    static final long PLAYING_MS = 15_000;
    /** The screen is on and nothing plays: little changes. */
    static final long QUIET_MS = 60_000;
    /**
     * The screen is off: nobody is looking. Only a slow check, so the notification can still go away by itself
     * (and the phone's radio is left alone). Every button press and the screen coming on ask at once.
     */
    static final long SCREEN_OFF_MS = 300_000;
    /** The notification goes away when the speaker has not been playing for this long (paused, stopped, or not reachable). */
    static final long IDLE_LIMIT_MS = 15 * 60_000;

    private long idleSince = -1;

    /** How long to wait before asking the speaker again. */
    static long delayMs(boolean screenOn, boolean playing) {
        if (!screenOn) {
            return SCREEN_OFF_MS;
        }
        return playing ? PLAYING_MS : QUIET_MS;
    }

    /**
     * Say what the speaker is doing now (at {@code nowMs}, a clock that only goes forward). True when it has not been
     * playing for {@link #IDLE_LIMIT_MS}, so the notification should go. Playing at any moment starts the count again.
     */
    boolean idleTooLong(boolean playing, long nowMs) {
        if (playing) {
            idleSince = -1;
            return false;
        }
        if (idleSince < 0) {
            idleSince = nowMs;
        }
        return nowMs - idleSince >= IDLE_LIMIT_MS;
    }
}
