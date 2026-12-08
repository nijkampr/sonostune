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
    public void aShortNameKeepsItsIdAndALongOneIsCut() {
        assertEquals("profile-film", Shortcuts.id("film"));
        String forty = "a".repeat(40);
        assertEquals("profile-" + forty, Shortcuts.id(forty));
        String longA = forty + "x";
        String longB = forty + "y";
        assertTrue(Shortcuts.id(longA).startsWith("profile-" + forty + "-"));
        assertTrue("the id stays short", Shortcuts.id("b".repeat(5000)).length() <= "profile-".length() + 40 + 1 + 8);
        assertTrue("two long names with the same start stay apart", !Shortcuts.id(longA).equals(Shortcuts.id(longB)));
    }

    @Test
    public void aCutNeverSplitsACharacter() {
        // an emoji is two chars: the cut falls between them
        String name = "a".repeat(39) + new String(Character.toChars(0x1F600)) + "tail";
        String id = Shortcuts.id(name);
        assertTrue(id.startsWith("profile-" + "a".repeat(39) + "-"));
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
