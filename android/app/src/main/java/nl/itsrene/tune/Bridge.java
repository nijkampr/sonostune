package nl.itsrene.tune;

/**
 * The two calls into the Rust library that work without the window. Each takes the speaker's address and
 * gives back one line of JSON, the same as `sonostune now --json` and `sonostune pause --json`.
 * They talk to the network: never call them on the main thread.
 */
final class Bridge {
    static {
        // the library is already loaded when the window is open; loading it again does nothing
        System.loadLibrary("sonostune_android");
    }

    private Bridge() {}

    /** The window's activity is being created: remember how many have been destroyed so far, before the Rust side starts. */
    static native void windowCreated();

    /** The phone's text size setting ({@code fontScale}, 1.0 is normal). The window zooms its text by it. Called at creation and when it changes. */
    static native void textScale(float scale);

    /** The window's activity is being destroyed: the Rust side puts the speaker back and ends the window's process. */
    static native void windowGone();

    /**
     * A volume key was pressed: 1 for up, -1 for down (see {@link VolumeKeys}). The Rust side only counts it and
     * wakes the window, so this is safe on the main thread. True when the window took the key, so the phone's own
     * volume must not change; false when it is not the window's to take.
     */
    static native boolean volumeKey(int direction);

    /**
     * The window is off the screen ({@code onStop}, #38): any measurement is stopped and the speaker put back. The Rust side waits
     * up to 2.5 seconds for that, so this is called on the main thread knowingly. The answer is a line of JSON (stopped, back).
     */
    static native String windowStopped();

    // The calls below are made by the Rust side, by name, from its search thread (src/app/find.rs, android/src/phone.rs).

    /** Take ({@code true}) or let go ({@code false}) of the multicast lock. */
    static void multicast(boolean on) {
        Finder.multicast(on);
    }

    /** The addresses of the speakers announcing themselves, one per line, looking for at most {@code waitMs}; null when the phone can't look. */
    static String serviceAddresses(int waitMs) {
        return Finder.serviceAddresses(waitMs);
    }

    /** What the phone is connected to, a {@link LinkKind} number. */
    static int link() {
        return Finder.link();
    }

    /** The microphone (#38), a {@link MicPermission} number. */
    static int micAccess() {
        return MicAccess.state();
    }

    /** Show the question for the microphone, if the rules allow it. */
    static void askMic() {
        MicAccess.ask();
    }

    /** Open the app's page in the phone's settings. */
    static void openMicSettings() {
        MicAccess.openSettings();
    }

    /** The microphone in use as "kind|name", or null. */
    static String micInput() {
        return MicAccess.input();
    }

    /** The clock rules (#88). The Rust side calls this when the window changed the rules: set the alarm again, and ask for the exact-alarm access the first time. */
    static void clockRulesChanged() {
        ClockAlarm.rulesChanged();
    }

    /** The Rust side asks: may a clock rule come up to an hour late (the exact-alarm access is not given)? */
    static boolean clockMayBeLate() {
        return ClockAlarm.mayBeLate();
    }

    /** The minutes of the day when a clock rule starts or ends, and whether to try again soon, as JSON. Reads the settings folder {@code dir}; {@code minute} is now. */
    static native String clockEdges(String dir, int minute);

    /** Make the speaker match the clock rules at {@code minute} (local time, after midnight), once. Talks to the network: not on the main thread. */
    static native String clockApply(String dir, int minute);

    static native String now(String address);

    static native String pause(String address);

    /**
     * One command for the favourite room, the room last used, for the widget and the tile (#40). {@code folder} is the settings
     * folder (see {@link Favourite#folder}). The commands: now, status, play, pause, louder, quieter, night_on, night_off, speech_on, speech_off. The answer is the JSON
     * of the matching command line command. It talks to the network: never call it on the main thread.
     */
    static native String favourite(String folder, String command);
}
