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
    static final String VIEW = "android.intent.action.VIEW";
    /** What the link in a profile's QR code starts with. The Rust side checks the rest, and nothing is saved before the person says yes. */
    static final String PROFILE_LINK = "sonostune://import?p=";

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

    /**
     * The link of a scanned profile, or null when the intent is not one: it has to open (not send) a link that starts the way ours do and is
     * not longer than a shared text may be. Only that text goes on, as a shared text.
     */
    static String profileLink(String action, String data) {
        if (!VIEW.equals(action) || data == null || !data.startsWith(PROFILE_LINK) || data.length() > MAX_TEXT) {
            return null;
        }
        return data;
    }

    /** The extra that proves a share came through {@link ShareActivity} in this process (a foreign app can't know it). */
    static boolean trusted(String given, String expected) {
        return given != null && expected != null && !expected.isEmpty() && given.equals(expected);
    }

    /**
     * True for an address of the app's own content providers: nothing of ours is for sharing, so it is never read. The authority is
     * read out of the address (a "user@" part is dropped and the port too) and compared whole: it is the package id, or the package id
     * and a dot and more. A look-alike such as "nl.itsrene.tunes" is somebody else's.
     */
    static boolean isOwn(String uri, String packageName) {
        if (uri == null || packageName == null || packageName.isEmpty() || uri.length() < 10) {
            return false;
        }
        String rest = uri.substring(10);
        int end = rest.length();
        for (char c : new char[] {'/', '?', '#'}) {
            int at = rest.indexOf(c);
            if (at >= 0 && at < end) {
                end = at;
            }
        }
        String authority = rest.substring(0, end);
        String host = authority.substring(authority.lastIndexOf('@') + 1);
        int colon = host.indexOf(':');
        if (colon >= 0) {
            host = host.substring(0, colon);
        }
        host = host.toLowerCase(java.util.Locale.ROOT);
        String own = packageName.toLowerCase(java.util.Locale.ROOT);
        return host.equals(own) || host.startsWith(own + ".");
    }

    boolean usable() {
        return !kind.isEmpty();
    }
}
