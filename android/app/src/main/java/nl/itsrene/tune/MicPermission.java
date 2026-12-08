package nl.itsrene.tune;

/**
 * The rules for asking for the microphone (#38), with no Android classes so a plain JVM test can run them. The microphone
 * is asked for only when the person taps measure, at most twice: after two no's (or when the system will not show the
 * question any more) the only way is the phone's settings. The Rust side reads the numbers (src/app/phone_mic.rs, Access).
 */
final class MicPermission {
    private MicPermission() {}

    static final int GRANTED = 0;
    static final int NOT_ASKED = 1;
    static final int DENIED_ONCE = 2;
    static final int BLOCKED = 3;
    /** The question is on the screen. */
    static final int ASKING = 4;

    /** How many no's end the asking. */
    static final int MAX_NOS = 2;

    /** Where things stand. {@code nos} is how many times the person said no (kept on the phone); {@code asking} is true while the question is shown. */
    static int state(boolean granted, int nos, boolean asking) {
        if (granted) {
            return GRANTED;
        }
        if (asking) {
            return ASKING;
        }
        if (nos >= MAX_NOS) {
            return BLOCKED;
        }
        return nos <= 0 ? NOT_ASKED : DENIED_ONCE;
    }

    /** May the question be shown now? Only when nothing is decided and it is not on the screen already. */
    static boolean mayAsk(int state) {
        return state == NOT_ASKED || state == DENIED_ONCE;
    }

    /** An answer with no result in it (the question was cancelled or turned down unseen) is not a no. */
    static boolean isAnswer(int resultCount) {
        return resultCount > 0;
    }

    /**
     * The number of no's after an answer. A yes starts the count again (the person may take it back in the settings and
     * be asked again later). A no counts one; and when the system says it will not ask again ({@code canAskAgain} false,
     * which is also what "don't ask again" does), it counts as the last.
     */
    static int afterAnswer(int nos, boolean granted, boolean canAskAgain) {
        if (granted) {
            return 0;
        }
        return canAskAgain ? Math.min(nos + 1, MAX_NOS) : MAX_NOS;
    }
}
