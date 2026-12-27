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

    /**
     * The phone's language as a tag such as {@code nl-NL} ({@code Locale.getDefault().toLanguageTag()}), and the app's files folder (where the
     * settings folder is, with the language picked in the window). Called by {@link App} in every process, before the first message is made.
     */
    static native void language(String tag, String filesDir);

    /** The phone's text size setting ({@code fontScale}, 1.0 is normal). The window zooms its text by it. Called at creation and when it changes. */
    static native void textScale(float scale);

    /** Whether the phone allows animations (false when "remove animations" or the animator scale is 0). The moving bars on Playing stand still without them. */
    static native void animations(boolean on);

    /**
     * The spaces the phone keeps for itself, in dp (not pixels): the status bar and the camera hole, the sides, the gesture bar or buttons, and how much of the bottom the keyboard
     * takes (0 when there is none). The window is drawn edge to edge and keeps clear of them itself, so its bar can reach the bottom of the screen. Called when they change.
     */
    static native void insets(float left, float top, float right, float bottom, float keyboard);

    /**
     * Another app shared something (#41): {@code kind} is "file" ({@code value} is the content address, {@code name} and {@code mime} what the
     * other app said about it) or "text". The Rust side checks it and keeps it until a room is picked and the person says yes; nothing plays.
     * Safe on the main thread: it only stores. The address is never logged.
     */
    static native void shared(String kind, String value, String name, String mime);

    /** The Rust side asks, from its own thread, to read a shared file: a file descriptor to read it from (the Rust side closes it), or -1. */
    static int openShared(String uri) {
        return MainActivity.openShared(uri);
    }

    /**
     * A profile from a long-press shortcut on the app icon (#145), applied to the favourite room: one line of JSON, the same as
     * {@code sonostune profile --json}. {@code folder} is the settings folder (see {@link Favourite#folder}). Talks to the network: not on the main thread.
     */
    static native String profile(String folder, String name);

    /** A tapped NFC tag (#145): {@code link} is the text on it. The library checks all of it, then applies the profile to the room it names. Same JSON. Not on the main thread. */
    static native String tag(String folder, String link);

    /** The profiles the icon's shortcuts are made for, one name per line. Reads files only. */
    static native String profileNames(String folder);

    // The calls below, to the end of the tag writer's, are made by the Rust side (android/src/phone.rs) from the window's thread.

    /** Wait for a tag and write this link to it (#145). */
    static void writeTag(String link) {
        TagWriter.write(link);
    }

    /** How writing is going: a {@link TagWriter} number. */
    static int tagState() {
        return TagWriter.state();
    }

    /** Stop waiting for a tag. */
    static void cancelTag() {
        TagWriter.cancel();
    }

    /** The window's activity is being destroyed: the Rust side puts the speaker back and ends the window's process. */
    static native void windowGone();

    /**
     * A volume key was pressed: 1 for up, -1 for down (see {@link VolumeKeys}). The Rust side only counts it and
     * wakes the window, so this is safe on the main thread. True when the window took the key, so the phone's own
     * volume must not change; false when it is not the window's to take.
     */
    static native boolean volumeKey(int direction);

    /**
     * Back was pressed (#205). True when the window took it (it goes one page back, or closes an open question or menu), so the activity stays open;
     * false when there is nothing to go back to or close. Only sets a flag and wakes the window, so it is safe on the main thread.
     */
    static native boolean backPressed();

    /**
     * The window is off the screen ({@code onStop}, #38): any measurement is stopped and the speaker put back. The Rust side waits
     * up to 2.5 seconds for that, so this is called on the main thread knowingly. The answer is a line of JSON (stopped, back).
     */
    static native String windowStopped();

    /** The window is on the screen again ({@code onStart}): the readers that paused in {@link #windowStopped} read now. */
    static native void windowShown();

    // The calls below are made by the Rust side, by name, from its search thread (src/app/find.rs, android/src/phone.rs).

    /** The first thing a search does: wait for the question about the home network, when one is on screen. Not under any lock of the Rust side. */
    static void awaitLocalNetwork() {
        Finder.awaitLocalNetwork();
    }

    /** The person came back from the settings and the home network is now allowed: a window that found nothing looks again. */
    static native void lookAgain();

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

    /** What the phone says about each of its microphones, or null. Called from a worker thread. */
    static String micFacts() {
        return MicAccess.facts();
    }

    // Say something (#307): the phone's text to speech, called by the Rust side from the thread of the announcement (src/app/phone_voice.rs).

    /** Is a text to speech engine installed? */
    static boolean speechEngine() {
        return Speech.engine();
    }

    /** Start writing the message into the file, in the language (a tag such as nl). False when it could not start. The text is never logged. */
    static boolean speechBegin(String text, String language, String path) {
        return Speech.begin(text, language, path);
    }

    /** A {@link SpeechRules} number: working, ready, no voice data, failed, no such language. */
    static int speechState() {
        return Speech.state();
    }

    /** Cut the engine off and let go of it. */
    static void speechCancel() {
        Speech.cancel();
    }

    // The backup page (#280): the phone's file picker, called by the Rust side (src/app/phone_backup.rs). No text of a backup is ever logged.

    /** Open "save as" with this suggested name, to write the text into the place the person picks. False when it could not open. */
    static boolean backupBeginSave(String name, String text) {
        return BackupPicker.beginSave(name, text);
    }

    /** Open the picker to choose a backup file to read. False when it could not open. */
    static boolean backupBeginOpen() {
        return BackupPicker.beginOpen();
    }

    /** A {@link BackupRules} number. A final answer is given once. */
    static int backupState() {
        return BackupPicker.state();
    }

    /** The text of the file that was read, once, or null. */
    static String backupText() {
        return BackupPicker.text();
    }

    /** Keep the phone's processor and Wi-Fi awake while a message plays and the music is put back. */
    static void speechAwake(boolean on) {
        Speech.awake(on);
    }

    // The text boxes (#311): the phone's clipboard and keyboard, called by the Rust side from the window's thread (src/app/phone_text.rs). Nothing typed, copied or pasted is logged.

    /** Put this text on the phone's clipboard. True only when the phone took it. */
    static boolean copyText(String text) {
        return TextClipboard.copy(text);
    }

    /** The text on the phone's clipboard (cut to what a box takes), or null. Read only when the person asked to paste: Android shows a notice for each read. */
    static String pasteText() {
        return TextClipboard.paste();
    }

    /** The keyboard reads the focused box again: another box took the focus, or the box wants another kind of keyboard. */
    static void restartKeyboard() {
        MainActivity.restartKeyboard();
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

    /**
     * The window picked this speaker: from now on this address means this unit id. A speaker that answers at the address as
     * another unit later is refused by every press (the notification says to open sonostune). Runs no network call.
     */
    static native void expect(String address, String unit);

    /** Called by the Rust side when the window has a speaker (picked or found again): the media notification starts for it, after asking about notifications once. */
    static void speakerChosen(String address, String unit) {
        MainActivity.speakerChosen(address, unit);
    }

    static native String pause(String address);

    /** Play again after a pause: the JSON of `sonostune resume --json`. */
    static native String resume(String address);

    /** The next track: the JSON of `sonostune next --json`. */
    static native String next(String address);

    /** The track before: the JSON of `sonostune previous --json`. */
    static native String previous(String address);

    /**
     * The phone's volume keys when the window is not the one taking them (the lock screen, the screen off):
     * {@code presses} is up minus down since the last call. The Rust side holds it to a few steps and to the limit for the keys it
     * reads from {@code configDir} (the settings folder, which this process does not get from the environment).
     * {@code recheck} (1) asks the speaker first whether it plays: the phone's last read is old, and a speaker that someone paused
     * elsewhere refuses the keys. Answers like {@code sonostune volume --json}, or the error object when a step is held back
     * (the limit, not playing, another speaker).
     */
    static native String volumeKeys(String address, int presses, String configDir, int recheck);

    /**
     * One command for the favourite room, the room last used, for the widget and the tile (#40). {@code folder} is the settings
     * folder (see {@link Favourite#folder}). The commands: now, status, play, pause, louder, quieter, night_on, night_off, speech_on, speech_off. The answer is the JSON
     * of the matching command line command. It talks to the network: never call it on the main thread.
     */
    static native String favourite(String folder, String command);

    // The call below is made by the Rust side (android/src/phone.rs) from the window's thread.

    /** One short tick of vibration, from the phone's own touch feedback (a slider passed zero, #312). Nothing when the person switched touch feedback off. */
    static void tick() {
        MainActivity.tick();
    }
}
