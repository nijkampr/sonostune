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

    /**
     * A Play key that is not from the notification or the lock screen (a headset, a car, a Bluetooth connect) resumes the
     * speaker only when the person used a notification button or the app within this time.
     */
    static final long RECENT_USE_MS = 5 * 60_000;
    /** How many times the notification question is asked in all: the first time a speaker is chosen, and once more later if the answer was not now. */
    static final int NOTIFICATION_ASKS = 2;

    private long idleSince = -1;

    /** The phone's last read of the speaker is fresh for this long: a volume key does not ask again within it. */
    static final long FRESH_READ_MS = 30_000;

    /** Must the first volume key of a burst read the speaker again? When the last read is older than {@link #FRESH_READ_MS}, or there was none (negative). */
    static boolean needsFreshRead(long lastReadMs, long nowMs) {
        return lastReadMs < 0 || nowMs < lastReadMs || nowMs - lastReadMs > FRESH_READ_MS;
    }

    /** May Pause, Next, Previous and the volume keys change the speaker? Only when the app or a notification button named it. */
    static boolean mayAct(boolean speakerFromApp) {
        return speakerFromApp;
    }

    /**
     * Should a Play key resume the speaker? The notification's and the lock screen's own buttons always do
     * ({@code fromSystemUi}). Any other source (a headset button, a car, a Bluetooth connect that sends Play by itself) only
     * when the person used a notification button or opened the app within {@link #RECENT_USE_MS}
     * ({@code lastUseMs} is when, on the same clock as {@code nowMs}; negative means never). Never when the speaker was
     * not given by the app or a notification button ({@code speakerFromApp} false).
     */
    static boolean playKeyAllowed(boolean fromSystemUi, boolean speakerFromApp, long lastUseMs, long nowMs) {
        // A speaker that only a media key told the service about (a process that was ended and started again by a headset)
        // is not one the person picked in this run: it can be read, never started.
        if (!speakerFromApp) {
            return false;
        }
        if (fromSystemUi) {
            return true;
        }
        return lastUseMs >= 0 && nowMs - lastUseMs >= 0 && nowMs - lastUseMs <= RECENT_USE_MS;
    }

    /**
     * Does an intent give the service its speaker? A media key's intent carries the speaker it was made for, which can be an old
     * one (the person picked another since): it is believed only when the service has no speaker at all.
     */
    static boolean takesSpeakerFromIntent(boolean mediaButton, boolean haveSpeaker) {
        return !(mediaButton && haveSpeaker);
    }

    /**
     * Should the next ask of the speaker, wanted at {@code newAtMs}, replace the one already waiting for {@code pendingAtMs}
     * (negative: none waiting)? Only when it is sooner: a slow ask after a button press must not push the quick follow-up away.
     */
    static boolean replacesPending(long pendingAtMs, long newAtMs) {
        return pendingAtMs < 0 || newAtMs < pendingAtMs;
    }

    /**
     * Ask the person about notifications now? Only when they are not allowed yet, not already asked in this run, and not asked
     * {@link #NOTIFICATION_ASKS} times before (a "not now" is asked once more, later).
     */
    static boolean askForNotifications(boolean allowed, int timesAsked, boolean askedThisRun) {
        return !allowed && !askedThisRun && timesAsked < NOTIFICATION_ASKS;
    }

    /** The Android version (API level) from which an app that targets it needs the person's OK to reach the home network. */
    static final int LOCAL_NETWORK_SDK = 37;

    /** Is the app kept off the home network until the person allows it? Only on {@link #LOCAL_NETWORK_SDK} and newer. */
    static boolean needsLocalNetworkPermission(int sdk) {
        return sdk >= LOCAL_NETWORK_SDK;
    }

    /**
     * Ask about the home network now? Only when Android keeps the app off it, the person has not allowed it, and it was not
     * already asked in this run. It is asked at every start until allowed: without it no speaker can be found.
     */
    static boolean askForLocalNetwork(int sdk, boolean allowed, boolean askedThisRun) {
        return needsLocalNetworkPermission(sdk) && !allowed && !askedThisRun;
    }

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
