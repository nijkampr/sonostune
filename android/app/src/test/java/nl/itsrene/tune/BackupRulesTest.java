package nl.itsrene.tune;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

import org.junit.Test;

public class BackupRulesTest {
    private static InputStream of(byte[] bytes) {
        return new ByteArrayInputStream(bytes);
    }

    private static byte[] filled(int n) {
        byte[] b = new byte[n];
        Arrays.fill(b, (byte) 'a');
        return b;
    }

    @Test
    public void theStateNumbersAreTheOnesRustReads() {
        // src/app/phone_backup.rs State::from_code: a change here is a change there
        assertEquals(0, BackupRules.IDLE);
        assertEquals(1, BackupRules.WAITING);
        assertEquals(2, BackupRules.SAVED);
        assertEquals(3, BackupRules.READ);
        assertEquals(4, BackupRules.CANCELLED);
        assertEquals(5, BackupRules.TOO_BIG);
        assertEquals(6, BackupRules.UNREADABLE);
        assertEquals(7, BackupRules.SAVE_FAILED);
        assertEquals(8, BackupRules.LOST);
        assertEquals(9, BackupRules.SAVE_OLD_KEPT);
        assertEquals(10, BackupRules.SAVE_OLD_DAMAGED);
        assertEquals(11, BackupRules.SAVE_REFUSED);
        assertEquals(12, BackupRules.SAVE_LEFT_OVER);
        assertEquals(13, BackupRules.SAVE_TIMED_OUT);
        assertEquals(14, BackupRules.NO_PICKER);
        assertEquals(1048576, BackupRules.MAX_BYTES);
    }

    @Test
    public void aBackupFileIsReadAsText() {
        BackupRules.Read r = BackupRules.read(of("sonostune-backup 1\nname Zolder é\n".getBytes(StandardCharsets.UTF_8)));
        assertEquals(BackupRules.READ, r.state);
        assertEquals("sonostune-backup 1\nname Zolder é\n", r.text);
    }

    @Test
    public void anEmptyFileIsReadAsEmptyTextAndRustSaysWhatIsWrongWithIt() {
        BackupRules.Read r = BackupRules.read(of(new byte[0]));
        assertEquals(BackupRules.READ, r.state);
        assertEquals("", r.text);
    }

    @Test
    public void aFileAtTheLimitIsReadAndOneByteOverIsTooBig() {
        assertEquals(BackupRules.READ, BackupRules.read(of(filled(BackupRules.MAX_BYTES))).state);
        BackupRules.Read over = BackupRules.read(of(filled(BackupRules.MAX_BYTES + 1)));
        assertEquals(BackupRules.TOO_BIG, over.state);
        assertNull(over.text);
    }

    @Test
    public void aStreamWithoutAnEndIsStoppedAtTheLimit() {
        final int[] taken = {0};
        InputStream endless = new InputStream() {
            @Override
            public int read() {
                taken[0]++;
                return 'a';
            }

            @Override
            public int read(byte[] b, int off, int len) {
                taken[0] += len;
                Arrays.fill(b, off, off + len, (byte) 'a');
                return len;
            }
        };
        assertEquals(BackupRules.TOO_BIG, BackupRules.read(endless).state);
        assertTrue("no more than one byte past the limit is taken in: " + taken[0], taken[0] <= BackupRules.MAX_BYTES + 1);
    }

    @Test
    public void bytesThatAreNotTextAreUnreadable() {
        // a lone continuation byte, and a truncated two-byte letter
        assertEquals(BackupRules.UNREADABLE, BackupRules.read(of(new byte[] {'a', (byte) 0x80, 'b'})).state);
        assertEquals(BackupRules.UNREADABLE, BackupRules.read(of(new byte[] {'a', (byte) 0xC3})).state);
        assertNull(BackupRules.decode(new byte[] {(byte) 0xFF}));
    }

    @Test
    public void aStreamThatFailsHalfwayOrIsMissingIsUnreadable() {
        InputStream broken = new InputStream() {
            private int n;

            @Override
            public int read() throws IOException {
                if (n++ < 3) {
                    return 'a';
                }
                throw new IOException("gone");
            }
        };
        assertEquals(BackupRules.UNREADABLE, BackupRules.read(broken).state);
        assertEquals(BackupRules.UNREADABLE, BackupRules.read(null).state);
    }

    @Test
    public void aTextThatIsTooBigIsNeverWritten() {
        assertArrayEquals("abc".getBytes(StandardCharsets.UTF_8), BackupRules.encode("abc"));
        assertNull(BackupRules.encode(null));
        assertNotNullOfLength(BackupRules.encode(new String(filled(BackupRules.MAX_BYTES), StandardCharsets.UTF_8)), BackupRules.MAX_BYTES);
        assertNull(BackupRules.encode(new String(filled(BackupRules.MAX_BYTES + 1), StandardCharsets.UTF_8)));
        // the limit counts bytes, not letters: 2 bytes each
        assertNull(BackupRules.encode("é".repeat(BackupRules.MAX_BYTES / 2 + 1)));
    }

    private static void assertNotNullOfLength(byte[] bytes, int length) {
        assertTrue(bytes != null && bytes.length == length);
    }

    @Test
    public void aWriteIsWholeOnlyWhenTheBytesReadBackAreTheBytesWritten() {
        byte[] a = {1, 2, 3};
        assertTrue(BackupRules.wroteWhole(a, new byte[] {1, 2, 3}));
        assertFalse(BackupRules.wroteWhole(a, new byte[] {1, 2}));
        assertFalse(BackupRules.wroteWhole(a, new byte[0]));
        assertFalse(BackupRules.wroteWhole(a, null));
        assertFalse(BackupRules.wroteWhole(null, new byte[] {1}));
    }

    @Test
    public void onlyAContentAddressOfAnotherAppIsAllowed() {
        assertTrue(BackupRules.addressAllowed("content://com.android.providers.downloads.documents/document/17", "nl.itsrene.tune"));
        assertTrue(BackupRules.addressAllowed("content://com.android.externalstorage.documents/document/primary%3ADocuments%2Fb.txt", "nl.itsrene.tune"));
        // a path in somebody's folder, or in ours, is never read
        assertFalse(BackupRules.addressAllowed("file:///data/data/nl.itsrene.tune/files/x", "nl.itsrene.tune"));
        assertFalse(BackupRules.addressAllowed("/sdcard/b.txt", "nl.itsrene.tune"));
        assertFalse(BackupRules.addressAllowed("https://example.com/b.txt", "nl.itsrene.tune"));
        assertFalse(BackupRules.addressAllowed(null, "nl.itsrene.tune"));
        assertFalse(BackupRules.addressAllowed("content://nl.itsrene.tune.files/x", "nl.itsrene.tune"));
        assertFalse(BackupRules.addressAllowed("content://nl.itsrene.tune/x", "nl.itsrene.tune"));
        // a look-alike is somebody else's
        assertTrue(BackupRules.addressAllowed("content://nl.itsrene.tunes/x", "nl.itsrene.tune"));
    }

    @Test
    public void theAnswerOfThePickerSaysWhatToDoNext() {
        // left the picker: nothing was chosen, for both kinds
        assertEquals(BackupRules.CANCELLED, BackupRules.afterPicker(true, false, false));
        assertEquals(BackupRules.CANCELLED, BackupRules.afterPicker(false, false, true));
        // a place that is not allowed is refused, and nothing is written to it
        assertEquals(BackupRules.SAVE_REFUSED, BackupRules.afterPicker(true, true, false));
        assertEquals(BackupRules.UNREADABLE, BackupRules.afterPicker(false, true, false));
        // a good place: go on and read or write
        assertEquals(BackupRules.WAITING, BackupRules.afterPicker(true, true, true));
        assertEquals(BackupRules.WAITING, BackupRules.afterPicker(false, true, true));
    }

    @Test
    public void whatADocumentHeldBeforeIsKnownOnlyWhenItIsCertain() {
        byte[] data = {1, 2, 3};
        // bytes that were read are kept, whatever the size says
        assertEquals(BackupRules.OLD_HELD, BackupRules.oldContent(3, data));
        assertEquals(BackupRules.OLD_HELD, BackupRules.oldContent(-1, data));
        assertEquals(BackupRules.OLD_HELD, BackupRules.oldContent(0, data));
        // empty: the read found nothing and the size does not say otherwise. A size of 0 without a read is not enough
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(0, null));
        assertEquals(BackupRules.OLD_EMPTY, BackupRules.oldContent(0, new byte[0]));
        assertEquals(BackupRules.OLD_EMPTY, BackupRules.oldContent(-1, new byte[0]));
        // a size above zero and nothing read, or a read that failed with no size: not known, so not written over
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(5, new byte[0]));
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(5, null));
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(-1, null));
        // too big to keep in memory
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(BackupRules.MAX_BYTES + 1L, null));
        assertEquals(BackupRules.OLD_UNKNOWN, BackupRules.oldContent(BackupRules.MAX_BYTES + 1L, data));
        assertEquals(BackupRules.OLD_HELD, BackupRules.oldContent(BackupRules.MAX_BYTES, data));
    }

    @Test
    public void onlyADocumentThatIsCertainlyEmptyMayBeDeleted() {
        assertTrue(BackupRules.mayDelete(0, new byte[0]));
        assertTrue(BackupRules.mayDelete(-1, new byte[0]));
        // the provider says 0 and the read found data: not empty
        assertFalse(BackupRules.mayDelete(0, new byte[] {1}));
        // the size alone is never enough
        assertFalse(BackupRules.mayDelete(0, null));
        assertFalse(BackupRules.mayDelete(1, new byte[0]));
        assertFalse(BackupRules.mayDelete(-1, null));
        assertFalse(BackupRules.mayDelete(BackupRules.MAX_BYTES + 1L, new byte[0]));
    }

    @Test
    public void aFailedWriteSaysWhatIsLeftAndADocumentThatHeldSomethingIsNeverCalledGone() {
        assertEquals(BackupRules.SAVE_FAILED, BackupRules.afterFailedWrite(BackupRules.OLD_EMPTY, true));
        assertEquals(BackupRules.SAVE_LEFT_OVER, BackupRules.afterFailedWrite(BackupRules.OLD_EMPTY, false));
        assertEquals(BackupRules.SAVE_OLD_KEPT, BackupRules.afterFailedWrite(BackupRules.OLD_HELD, true));
        assertEquals(BackupRules.SAVE_OLD_DAMAGED, BackupRules.afterFailedWrite(BackupRules.OLD_HELD, false));
        assertEquals(BackupRules.SAVE_REFUSED, BackupRules.afterFailedWrite(BackupRules.OLD_UNKNOWN, true));
    }
}
