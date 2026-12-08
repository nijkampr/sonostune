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
    /** The package id: the start of the address of every content provider of ours. */
    static final String OWN_PACKAGE = "nl.itsrene.tune";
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
        if (audio && stream != null && stream.regionMatches(true, 0, "content://", 0, 10) && !isOwn(stream, OWN_PACKAGE)) {
            return new ShareIntent(FILE, stream);
        }
        if (text != null && !text.trim().isEmpty() && (type == null || type.toLowerCase(java.util.Locale.ROOT).startsWith("text/"))) {
            return new ShareIntent(TEXT, text.length() > MAX_TEXT ? text.substring(0, MAX_TEXT) : text);
        }
        return new ShareIntent(NONE, "");
    }

    /** The extra that proves a share came through {@link ShareActivity} in this process (a foreign app can't know it). */
    static boolean trusted(String given, String expected) {
        return given != null && expected != null && !expected.isEmpty() && given.equals(expected);
    }

    /** True for an address of the app's own content providers: nothing of ours is for sharing, so it is never read. */
    static boolean isOwn(String uri, String packageName) {
        if (uri == null || packageName == null || uri.length() < 10) {
            return false;
        }
        return uri.substring(10).toLowerCase(java.util.Locale.ROOT).startsWith(packageName.toLowerCase(java.util.Locale.ROOT));
    }

    boolean usable() {
        return !kind.isEmpty();
    }
}
