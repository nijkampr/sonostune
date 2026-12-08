package nl.itsrene.tune;

import java.util.List;

/**
 * Which tapped tag is ours to act on (#145). Any app can start {@link TagActivity} with an intent of its own, so a tag counts only when
 * it came as the system's tag dispatch (the action, and the tag itself riding along, which an app can't make) and its first record is a
 * link of ours. The Rust side then checks the whole link again before anything is applied. No Android classes in here, so a plain JVM
 * test can run it.
 */
final class TagIntent {
    private TagIntent() {}

    /** The action the system uses when a tag with a link on it is tapped. */
    static final String ACTION = "android.nfc.action.NDEF_DISCOVERED";
    /** What every link of ours starts with (src/app/tag.rs has the same). */
    static final String PREFIX = "sonostune://profile?";
    /** A tag is small; a longer text is not ours. */
    static final int MAX_LINK = 200;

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
