package nl.itsrene.tune;

/**
 * What another app sent to sonostune's share entry (#41), reduced to what the Rust side is told: a file ("file" and its
 * content address) or a text ("text"). No Android classes, so a plain JVM test can run it. Nothing is trusted here either:
 * the Rust side checks the address, the type and the text again, and nothing plays until the person has picked a room and said yes.
 */
final class ShareIntent {
    /** What the Rust side reads for "no usable share". */
    static final String NONE = "";
    static final String FILE = "file";
    static final String TEXT = "text";
    /** Longer text is cut here, before it crosses into the Rust side. The Rust side cuts again, shorter. */
    static final int MAX_TEXT = 4000;
    static final String SEND = "android.intent.action.SEND";

    final String kind;
    final String value;

    private ShareIntent(String kind, String value) {
        this.kind = kind;
        this.value = value;
    }

    /**
     * @param action the intent's action: only a single share counts (not a list, not a launch)
     * @param type the type the other app named, or null
     * @param text the shared text, or null
     * @param stream the content address of the shared file, or null
     */
    static ShareIntent of(String action, String type, String text, String stream) {
        if (!SEND.equals(action)) {
            return new ShareIntent(NONE, "");
        }
        boolean audio = type != null && (type.toLowerCase(java.util.Locale.ROOT).startsWith("audio/") || type.equalsIgnoreCase("application/ogg"));
        // an address is only taken for a file when it is a content address: a file:// path (someone's app folder) is never read
        if (audio && stream != null && stream.regionMatches(true, 0, "content://", 0, 10)) {
            return new ShareIntent(FILE, stream);
        }
        if (text != null && !text.trim().isEmpty() && (type == null || type.toLowerCase(java.util.Locale.ROOT).startsWith("text/"))) {
            return new ShareIntent(TEXT, text.length() > MAX_TEXT ? text.substring(0, MAX_TEXT) : text);
        }
        return new ShareIntent(NONE, "");
    }

    boolean usable() {
        return !kind.isEmpty();
    }
}
