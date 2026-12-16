package nl.itsrene.tune;

/** The choices about the phone's movements that need no Android classes, so a plain JVM tests them (#312). */
final class MotionRules {
    /** A tick of vibration needs this long after the one before: a slider that shivers around zero never buzzes. The window asks for one tick for each crossing. */
    static final long TICK_GAP_MS = 120;

    private MotionRules() {}

    /** The phone's animator duration scale: 0 means the person switched animations off, and a scale that makes no sense is taken as off too. */
    static boolean animationsAllowed(float animatorScale) {
        return animatorScale > 0f && !Float.isNaN(animatorScale) && !Float.isInfinite(animatorScale);
    }

    /** Is a tick due now? {@code lastMs} is when the last one was given, or a negative number when there was none yet. */
    static boolean tickDue(long lastMs, long nowMs) {
        return lastMs < 0 || nowMs - lastMs >= TICK_GAP_MS || nowMs < lastMs;
    }
}
