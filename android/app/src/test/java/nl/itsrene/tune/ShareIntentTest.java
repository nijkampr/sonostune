package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class ShareIntentTest {
    private static final String SEND = "android.intent.action.SEND";
    private static final String CONTENT = "content://media.example/audio/42";

    @Test
    public void anAudioFileIsAFile() {
        ShareIntent s = ShareIntent.of(SEND, "audio/mpeg", null, CONTENT);
        assertEquals(ShareIntent.FILE, s.kind);
        assertEquals(CONTENT, s.value);
        assertTrue(s.usable());
        assertEquals(ShareIntent.FILE, ShareIntent.of(SEND, "AUDIO/FLAC", null, CONTENT).kind);
        assertEquals(ShareIntent.FILE, ShareIntent.of(SEND, "application/ogg", null, "CONTENT://x/1").kind);
    }

    @Test
    public void aFileWinsOverTheTextThatCameWithIt() {
        assertEquals(ShareIntent.FILE, ShareIntent.of(SEND, "audio/mpeg", "Song by Band", CONTENT).kind);
    }

    @Test
    public void aPathOrAWebAddressIsNeverAFile() {
        for (String bad : new String[] {"file:///data/data/nl.itsrene.tune/files/sonostune/speaker", "/sdcard/a.mp3", "https://s.example/a.mp3", "content:/x", ""}) {
            ShareIntent s = ShareIntent.of(SEND, "audio/mpeg", null, bad);
            assertFalse(bad, s.usable());
        }
    }

    @Test
    public void textIsTextAndIsCut() {
        ShareIntent s = ShareIntent.of(SEND, "text/plain", "Jazz\nhttps://s.example/jazz", null);
        assertEquals(ShareIntent.TEXT, s.kind);
        assertEquals("Jazz\nhttps://s.example/jazz", s.value);
        StringBuilder long_ = new StringBuilder();
        for (int i = 0; i < 10000; i++) {
            long_.append('a');
        }
        assertEquals(ShareIntent.MAX_TEXT, ShareIntent.of(SEND, "text/plain", long_.toString(), null).value.length());
    }

    @Test
    public void emptyOrOtherThingsAreNotUsable() {
        assertFalse(ShareIntent.of(SEND, "text/plain", "   ", null).usable());
        assertFalse(ShareIntent.of(SEND, "text/plain", null, null).usable());
        assertFalse(ShareIntent.of(SEND, "image/png", "https://s.example/a.png", CONTENT).usable());
        assertFalse(ShareIntent.of(SEND, "video/mp4", null, CONTENT).usable());
        assertFalse(ShareIntent.of(SEND, null, null, null).usable());
    }

    @Test
    public void onlyASingleShareCounts() {
        assertFalse(ShareIntent.of("android.intent.action.SEND_MULTIPLE", "audio/mpeg", null, CONTENT).usable());
        assertFalse(ShareIntent.of("android.intent.action.MAIN", "text/plain", "https://s.example/a", null).usable());
        assertFalse(ShareIntent.of(null, "text/plain", "https://s.example/a", null).usable());
    }

    @Test
    public void textWithNoTypeIsStillText() {
        assertEquals(ShareIntent.TEXT, ShareIntent.of(SEND, null, "https://s.example/a", null).kind);
    }

    @Test
    public void onlyTheShareActivityOfThisProcessIsTrusted() {
        assertTrue(ShareIntent.trusted("abc", "abc"));
        assertFalse(ShareIntent.trusted("abd", "abc"));
        assertFalse(ShareIntent.trusted(null, "abc"));
        assertFalse(ShareIntent.trusted("abc", null));
        assertFalse(ShareIntent.trusted("", ""));
    }

    @Test
    public void theAppsOwnProvidersAreNeverShared() {
        assertTrue(ShareIntent.isOwn("content://nl.itsrene.tune.debug.files/x", "nl.itsrene.tune"));
        assertTrue(ShareIntent.isOwn("content://nl.itsrene.tune.debug.files/x", "nl.itsrene.tune.debug"));
        assertTrue(ShareIntent.isOwn("CONTENT://NL.ITSRENE.TUNE/x", "nl.itsrene.tune"));
        assertFalse(ShareIntent.isOwn("content://media.example/1", "nl.itsrene.tune"));
        assertTrue(ShareIntent.isOwn("content://someone@nl.itsrene.tune.files/x", "nl.itsrene.tune"));
        assertTrue(ShareIntent.isOwn("content://nl.itsrene.tune:80/x", "nl.itsrene.tune"));
        assertTrue(ShareIntent.isOwn("content://nl.itsrene.tune?x=1", "nl.itsrene.tune"));
        assertFalse(ShareIntent.isOwn("content://nl.itsrene.tunes/x", "nl.itsrene.tune"));
        assertFalse(ShareIntent.isOwn("content://media.example/nl.itsrene.tune/x", "nl.itsrene.tune"));
        assertFalse(ShareIntent.isOwn("content://nl.itsrene.tune@media.example/x", "nl.itsrene.tune"));
        assertFalse(ShareIntent.isOwn(null, "nl.itsrene.tune"));
        assertEquals(ShareIntent.NONE, ShareIntent.of(SEND, "audio/mpeg", null, "content://nl.itsrene.tune.files/x").kind);
    }

    @Test
    public void theLinkOfAProfileCodeIsTakenWhenItIsOpened() {
        String link = "sonostune://import?p=sonostune1:AbC-_9.0123abcd";
        assertEquals(link, ShareIntent.profileLink("android.intent.action.VIEW", link));
    }

    @Test
    public void anythingElseIsNotAProfileLink() {
        String link = "sonostune://import?p=sonostune1:AbC-_9.0123abcd";
        // sent, not opened: the share entry reads those as text already
        assertNull(ShareIntent.profileLink(SEND, link));
        assertNull(ShareIntent.profileLink(null, link));
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", null));
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", ""));
        // the tag's own link, another host, another scheme
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", "sonostune://profile?room=A&name=B"));
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", "https://s.example/?p=" + link));
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", "content://nl.itsrene.tune/import?p=x"));
        // longer than a shared text may be
        StringBuilder big = new StringBuilder("sonostune://import?p=");
        while (big.length() <= ShareIntent.MAX_TEXT) {
            big.append('a');
        }
        assertNull(ShareIntent.profileLink("android.intent.action.VIEW", big.toString()));
    }
}
