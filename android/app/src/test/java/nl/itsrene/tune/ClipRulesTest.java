package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class ClipRulesTest {
    @Test
    public void noClipAndAnEmptyClipAreNothing() {
        assertNull(ClipRules.tidy(null, 10));
        assertNull(ClipRules.tidy("", 10));
    }

    @Test
    public void aShortClipIsKeptWhole() {
        assertEquals("Dinner is ready", ClipRules.tidy("Dinner is ready", 100));
        assertEquals("abc", ClipRules.tidy("abc", 3));
    }

    @Test
    public void aLongClipIsCutAtTheLimit() {
        assertEquals("abc", ClipRules.tidy("abcdef", 3));
        assertEquals(ClipRules.LONGEST, ClipRules.tidy("x".repeat(ClipRules.LONGEST + 5), ClipRules.LONGEST).length());
    }

    @Test
    public void aCutNeverSplitsAnEmoji() {
        String music = "🎵";
        // the limit falls between the two halves: the whole emoji is left off
        assertEquals("ab", ClipRules.tidy("ab" + music + "cd", 3));
        // the limit falls after the emoji: it stays
        assertEquals("ab" + music, ClipRules.tidy("ab" + music + "cd", 4));
    }

    @Test
    public void aClipThatIsOnlyOneHalfCutAwayIsNothing() {
        assertNull(ClipRules.tidy("🎵", 1));
        assertNull(ClipRules.tidy("abc", 0));
    }

    @Test
    public void accentsAndTextAreKept() {
        assertEquals("café über", ClipRules.tidy("café über", 50));
    }

    @Test
    public void onlyAClipThatSaysTextIsPasted() {
        assertTrue(ClipRules.isText(new String[] {"text/plain"}));
        assertTrue(ClipRules.isText(new String[] {"text/html", "text/plain"}));
        // a picture, a file and a list of addresses are not text: their "text" would be a content:// address
        assertFalse(ClipRules.isText(new String[] {"image/png"}));
        assertFalse(ClipRules.isText(new String[] {"text/uri-list"}));
        assertFalse(ClipRules.isText(new String[] {}));
        assertFalse(ClipRules.isText(null));
    }
}
