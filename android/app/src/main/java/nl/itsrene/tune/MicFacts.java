package nl.itsrene.tune;

/**
 * What the phone's maker says about one microphone, as a line of text for the Rust side (src/domain/phone_mics.rs reads it).
 * No Android classes: the numbers are {@code MicrophoneInfo}'s, and a plain JVM test runs it.
 */
final class MicFacts {
    private MicFacts() {}

    /**
     * "place|sensitivity|quietest|loudest|hz:db,hz:db". A number the phone does not know is "-". A point of the curve
     * with a number that is not known is left out, and so is one without its other half.
     */
    static String line(int place, float sensitivity, float quietest, float loudest, float[] hz, float[] db) {
        StringBuilder out = new StringBuilder();
        out.append(place).append('|').append(number(sensitivity)).append('|').append(number(quietest)).append('|').append(number(loudest)).append('|');
        boolean first = true;
        for (int i = 0; i < Math.min(hz.length, db.length); i++) {
            if (!known(hz[i]) || !known(db[i])) {
                continue;
            }
            if (!first) {
                out.append(',');
            }
            first = false;
            out.append(hz[i]).append(':').append(db[i]);
        }
        return out.toString();
    }

    /** Android says "unknown" with the lowest float there is ({@code SENSITIVITY_UNKNOWN}, {@code SPL_UNKNOWN}). */
    private static boolean known(float v) {
        return !Float.isNaN(v) && !Float.isInfinite(v) && v != -Float.MAX_VALUE;
    }

    private static String number(float v) {
        return known(v) ? Float.toString(v) : "-";
    }
}
