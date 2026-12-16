package nl.itsrene.tune;

/**
 * What is taken off the phone's clipboard for a paste (#311). The window's boxes hold one line of a name or a message, so a clip is
 * cut to a length that is more than any of them takes, and never in the middle of a letter that is two units long (an emoji): a
 * half letter would not be text.
 */
final class ClipRules {
    /** The most characters taken in one paste. The Rust side has the same number ({@code LONGEST_PASTE}). */
    static final int LONGEST = 10_000;

    private ClipRules() {}

    /**
     * Whether a clip is text, by what its description says it holds. A picture or a file is not: asked for text, Android would give back its
     * content:// address, and a person who pastes a picture does not want that address in a name box.
     */
    static boolean isText(String[] mimeTypes) {
        if (mimeTypes == null) {
            return false;
        }
        for (String type : mimeTypes) {
            if ("text/plain".equals(type) || "text/html".equals(type)) {
                return true;
            }
        }
        return false;
    }

    /** The text of a clip, cut to {@code max} units; null when there is none (nothing on the clipboard, or an empty text). */
    static String tidy(CharSequence clip, int max) {
        if (clip == null || clip.length() == 0 || max <= 0) {
            return null;
        }
        int end = Math.min(clip.length(), max);
        // a cut between the two halves of a pair would leave half a letter: leave the whole pair off
        if (end < clip.length() && Character.isHighSurrogate(clip.charAt(end - 1)) && Character.isLowSurrogate(clip.charAt(end))) {
            end--;
        }
        return end == 0 ? null : clip.subSequence(0, end).toString();
    }
}
