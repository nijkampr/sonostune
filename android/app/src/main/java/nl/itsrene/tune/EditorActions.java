package nl.itsrene.tune;

/**
 * The keyboard's Enter and Done keys, as the window gets them. The window's text input (GameActivity) turns each of them into an
 * "editor action" and never into a key, and the window library drops that action (#298). MainActivity turns an action back into the
 * Enter key, which every box already understands. The input sends the action once for the key going down and once for it coming up,
 * so one press arrives twice a few milliseconds apart: this lets the first through and holds back the second.
 */
final class EditorActions {
    /** A second action sooner than this after the last one is the same press. No hand presses a key twice in that time. */
    static final long SAME_PRESS_MS = 150;

    private long lastTaken = Long.MIN_VALUE;

    /** True when an action at this time (milliseconds, from a clock that only goes forward) is a press of its own. */
    boolean takes(long nowMs) {
        if (lastTaken != Long.MIN_VALUE && nowMs - lastTaken < SAME_PRESS_MS) {
            return false;
        }
        lastTaken = nowMs;
        return true;
    }
}
