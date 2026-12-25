package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import java.util.Collections;

import org.junit.Test;

public class TagIntentTest {
    private static final String LINK = "sonostune://profile?room=Den&name=film";

    @Test
    public void aTagOfOursIsRead() {
        assertEquals(LINK, TagIntent.link(TagIntent.ACTION, true, Arrays.asList(LINK, null)));
        // the scheme may come back in capitals
        assertEquals("SONOSTUNE://Profile?room=Den&name=film", TagIntent.link(TagIntent.ACTION, true, Collections.singletonList("SONOSTUNE://Profile?room=Den&name=film")));
    }

    @Test
    public void anIntentThatIsNotTheSystemsTagDispatchIsRefused() {
        assertNull("another action", TagIntent.link("android.intent.action.VIEW", true, Collections.singletonList(LINK)));
        assertNull("no tag with it: an app made this intent", TagIntent.link(TagIntent.ACTION, false, Collections.singletonList(LINK)));
        assertNull("no action", TagIntent.link(null, true, Collections.singletonList(LINK)));
    }

    @Test
    public void onlyAFirstRecordThatIsOurLinkCounts() {
        assertNull(TagIntent.link(TagIntent.ACTION, true, null));
        assertNull(TagIntent.link(TagIntent.ACTION, true, Collections.<String>emptyList()));
        assertNull("the first record is not a link", TagIntent.link(TagIntent.ACTION, true, Arrays.asList(null, LINK)));
        assertNull("a link of ours second", TagIntent.link(TagIntent.ACTION, true, Arrays.asList("https://example.com/", LINK)));
        for (String bad : new String[] {"", "sonostune://other?room=Den&name=film", "sonostune://profile", "http://profile?room=Den&name=film", "xsonostune://profile?room=Den"}) {
            assertNull(bad, TagIntent.link(TagIntent.ACTION, true, Collections.singletonList(bad)));
        }
    }

    @Test
    public void onlyABlankTagOrOneOfOursIsWrittenOver() {
        assertTrue(TagIntent.overwritable(true, null));
        assertTrue(TagIntent.overwritable(false, LINK));
        assertTrue(TagIntent.overwritable(false, "SONOSTUNE://Profile?room=Den&name=film"));
        assertFalse(TagIntent.overwritable(false, null));
        assertFalse(TagIntent.overwritable(false, "https://example.com/"));
        assertFalse(TagIntent.overwritable(false, "sonostune://other?x=1"));
    }

    @Test
    public void aTagWithNoMessageIsFormattedOnlyWhenWhatFormattingWritesOverIsEmpty() {
        assertTrue(TagIntent.blankPages(new byte[32]));
        assertFalse("nothing was read: we can't tell", TagIntent.blankPages(null));
        assertFalse(TagIntent.blankPages(new byte[0]));
        byte[] last = new byte[32];
        last[31] = 1;
        assertFalse("one byte of somebody's data is enough", TagIntent.blankPages(last));
        byte[] first = new byte[32];
        first[0] = (byte) 0xE1;
        assertFalse("a capability page of someone else", TagIntent.blankPages(first));
    }

    @Test
    public void aLinkThatIsTooLongIsRefused() {
        StringBuilder name = new StringBuilder();
        for (int i = 0; i < TagIntent.MAX_LINK; i++) {
            name.append('a');
        }
        assertNull(TagIntent.link(TagIntent.ACTION, true, Collections.singletonList(TagIntent.PREFIX + "room=Den&name=" + name)));
    }
}
