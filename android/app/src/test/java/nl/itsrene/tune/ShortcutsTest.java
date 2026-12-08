package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;

import org.junit.Test;

public class ShortcutsTest {
    @Test
    public void theNamesComeInOrderWithoutBlanksOrRepeats() {
        assertEquals(Arrays.asList("film", "music", "my tv"), Shortcuts.pick("film\nmusic\n\n  \nmy tv\nfilm\n", 10));
        assertEquals(Arrays.asList("film", "music"), Shortcuts.pick("film\r\nmusic\r\n", 10));
    }

    @Test
    public void theListIsCutAtWhatTheLauncherAllows() {
        assertEquals(Arrays.asList("film", "music"), Shortcuts.pick("film\nmusic\nlate\nparty", 2));
        assertTrue(Shortcuts.pick("film", 0).isEmpty());
    }

    @Test
    public void noAnswerIsNoShortcuts() {
        assertTrue(Shortcuts.pick(null, 5).isEmpty());
        assertTrue(Shortcuts.pick("", 5).isEmpty());
    }

    @Test
    public void aLabelStartsWithACapital() {
        assertEquals("Film", Shortcuts.label("film"));
        assertEquals("My tv", Shortcuts.label("my tv"));
        assertEquals("", Shortcuts.label(""));
        assertEquals("1 night", Shortcuts.label("1 night"));
    }
}
