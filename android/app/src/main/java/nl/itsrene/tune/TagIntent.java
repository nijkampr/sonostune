package nl.itsrene.tune;

import java.util.List;

/**
 * Which tapped tag is ours to act on (#145). Any app can start {@link TagActivity} with an intent of its own, and an app that has handled a
 * real tag can attach it to a forged intent, so nothing here proves a tag was tapped. This only drops the casual cases: another action, no
 * tag object, a first record that is not a link of ours (the scheme and host are matched without regard to case). The protection is in the Rust
 * side, which checks the whole link strictly, that the profile exists and that the room is one the app already knows. No Android classes in
 * here, so a plain JVM test can run it.
 */
final class TagIntent {
    private TagIntent() {}

    /** The action the system uses when a tag with a link on it is tapped. */
    static final String ACTION = "android.nfc.action.NDEF_DISCOVERED";
    /** What every link of ours starts with (src/app/tag.rs has the same). */
    static final String PREFIX = "sonostune://profile?";
    /** A tag is small; a longer text is not ours. */
    static final int MAX_LINK = 200;

    /** Whether a tag may be written over: it is blank, or its first record is a link of ours (an older tag of ours). Anything else is somebody's data. */
    static boolean overwritable(boolean blank, String firstUri) {
        return blank || (firstUri != null && firstUri.regionMatches(true, 0, PREFIX, 0, PREFIX.length()));
    }

    /**
     * Whether a tag with no NDEF message at all is empty, as far as we can tell: the pages that formatting writes over (the capability page and the
     * start of the data) were read and every byte is zero. Nothing read, or anything but zero, is somebody's data. A tag that can't be read at
     * all (a MIFARE Classic card keeps its blocks behind keys we don't have) is never called blank, so it is never formatted.
     */
    static boolean blankPages(byte[] pages) {
        if (pages == null || pages.length == 0) {
            return false;
        }
        for (byte b : pages) {
            if (b != 0) {
                return false;
            }
        }
        return true;
    }

    /**
     * The link on the tag, or null when this is not a tag of ours. {@code uris} are the links of the tag's first message's records,
     * in order, with null for a record that is not a link; only the first record is read (the app record that opens the app comes last).
     */
    static String link(String action, boolean hasTag, List<String> uris) {
        if (!ACTION.equals(action) || !hasTag || uris == null || uris.isEmpty()) {
            return null;
        }
        String first = uris.get(0);
        if (first == null || first.length() > MAX_LINK || !first.regionMatches(true, 0, PREFIX, 0, PREFIX.length())) {
            return null;
        }
        return first;
    }
}
