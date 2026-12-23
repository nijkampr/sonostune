package nl.itsrene.tune;

/**
 * Where the one backup request stands (#280). A plain class: the picker's glue ({@link BackupPicker}) and the Rust side's polling meet
 * here, and a plain JVM tests every turn. At most one request is open. A finished answer is given once. An answer that arrives for a
 * request nobody made in this run of the app (the app was ended while the picker was open) is {@link BackupRules#LOST}.
 *
 * <p>Every request has a number. A late answer of an old request (a read that came back after the time was up) finds a new number and
 * changes nothing.
 */
final class BackupSlot {
    static final int NONE = 0;
    static final int SAVE = 1;
    static final int OPEN = 2;

    private int kind = NONE;
    private int state = BackupRules.IDLE;
    private long number;
    private String held;
    private String text;
    private long lostAt;

    /** Start a request. False when one is open already (a second tap, or a result still to come). The number of the request is {@link #number}. */
    synchronized boolean begin(int newKind, String heldText) {
        if (kind != NONE) {
            return false;
        }
        number++;
        kind = newKind;
        state = BackupRules.WAITING;
        held = heldText;
        text = null;
        return true;
    }

    synchronized long number() {
        return number;
    }

    /** SAVE, OPEN, or NONE when no request is open. */
    synchronized int kind() {
        return kind;
    }

    /** The text to write for a save: kept here, never given to Rust again. */
    synchronized String held() {
        return held;
    }

    /** End request {@code which} with a final state (and the text of a read). False when it is not the open one any more. */
    synchronized boolean finish(long which, int finalState, String readText) {
        if (kind == NONE || which != number) {
            return false;
        }
        kind = NONE;
        held = null;
        state = finalState;
        text = finalState == BackupRules.READ ? readText : null;
        return true;
    }

    /** An answer came and no request is open: say so, once, to whoever asks next. */
    synchronized void lost(long nowMillis) {
        if (kind == NONE) {
            state = BackupRules.LOST;
            text = null;
            lostAt = nowMillis;
        }
    }

    /**
     * The state. A final one is given once, then it is {@link BackupRules#IDLE}; waiting stays. A lost one nobody asked for in
     * {@link BackupRules#LOST_STAYS_MILLIS} is dropped.
     */
    synchronized int take(long nowMillis) {
        int now = state;
        if (now == BackupRules.LOST && nowMillis - lostAt > BackupRules.LOST_STAYS_MILLIS) {
            state = BackupRules.IDLE;
            return BackupRules.IDLE;
        }
        if (now != BackupRules.WAITING && now != BackupRules.READ) {
            state = BackupRules.IDLE;
        }
        return now;
    }

    /** The text of a read, once. Asking again gives null, and so does a request that did not end in a read. */
    synchronized String takeText() {
        String t = text;
        if (t != null) {
            text = null;
            if (state == BackupRules.READ) {
                state = BackupRules.IDLE;
            }
        }
        return t;
    }
}
