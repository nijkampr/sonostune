package nl.itsrene.tune;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.io.IOException;
import java.util.Arrays;

import org.junit.Test;

public class BackupWriteTest {
    private static final byte[] NEW = "sonostune-backup 1\nnew\nend\n".getBytes();
    private static final byte[] OLD = "an older backup the person cares about".getBytes();

    /** A stand-in document that does what the test says, and counts what was done to it. */
    private static class Doc implements BackupWrite.Document {
        byte[] content;
        /** What the provider says: -2 means "the question fails", -1 means "does not say". */
        long reportedSize;
        boolean readFails;
        boolean tooBig;
        /** The writes (1 is the first) that throw after cutting the file to a half. */
        int failWrite;
        /** The writes that keep what was asked but a byte short, so the read back is short. */
        int shortWrite;
        boolean deleteFails;
        boolean deleted;
        int writes;
        int reads;
        int deletes;
        /** Run when a write starts: a test makes the time run out in the middle of it. */
        Runnable duringWrite = () -> {};

        Doc(byte[] content, long reportedSize) {
            this.content = content;
            this.reportedSize = reportedSize;
        }

        @Override
        public long size() throws IOException {
            if (reportedSize == -2) {
                throw new IOException("size");
            }
            return reportedSize;
        }

        @Override
        public byte[] read(int max) throws IOException {
            reads++;
            if (readFails) {
                throw new IOException("read");
            }
            if (tooBig || content.length > max) {
                return null;
            }
            return content.clone();
        }

        @Override
        public void write(byte[] bytes) throws IOException {
            writes++;
            duringWrite.run();
            if (writes == failWrite) {
                content = Arrays.copyOf(bytes, bytes.length / 2);
                throw new IOException("write");
            }
            content = writes == shortWrite ? Arrays.copyOf(bytes, bytes.length - 1) : bytes.clone();
        }

        @Override
        public boolean delete() {
            deletes++;
            if (deleteFails) {
                return false;
            }
            deleted = true;
            return true;
        }
    }

    /** A deadline that has not come. */
    private static BackupWrite.Deadline onTime() {
        return new BackupWrite.Deadline();
    }

    /** A deadline that has come already. */
    private static BackupWrite.Deadline late() {
        BackupWrite.Deadline d = new BackupWrite.Deadline();
        assertTrue(d.expire());
        return d;
    }

    @Test
    public void aNewEmptyFileIsWrittenAndReadBackBeforeItIsCalledSaved() {
        Doc doc = new Doc(new byte[0], 0);
        assertEquals(BackupRules.SAVED, BackupWrite.run(doc, NEW, onTime()));
        assertArrayEquals(NEW, doc.content);
        assertFalse(doc.deleted);
    }

    @Test
    public void aSizeThatIsNotSaidIsFoundOutByReading() {
        Doc doc = new Doc(new byte[0], -1);
        assertEquals(BackupRules.SAVED, BackupWrite.run(doc, NEW, onTime()));
        Doc nosize = new Doc(new byte[0], -2);
        assertEquals(BackupRules.SAVED, BackupWrite.run(nosize, NEW, onTime()));
        assertArrayEquals(NEW, nosize.content);
    }

    @Test
    public void aNewFileThatCouldNotBeWrittenWholeIsDeletedAndNothingIsLeft() {
        Doc doc = new Doc(new byte[0], 0);
        doc.failWrite = 1;
        assertEquals(BackupRules.SAVE_FAILED, BackupWrite.run(doc, NEW, onTime()));
        assertTrue(doc.deleted);
        // the same when the write goes through but the read back is short
        Doc shortRead = new Doc(new byte[0], 0);
        shortRead.shortWrite = 1;
        assertEquals(BackupRules.SAVE_FAILED, BackupWrite.run(shortRead, NEW, onTime()));
        assertTrue(shortRead.deleted);
    }

    @Test
    public void aNewFileThatCannotBeDeletedIsSaidToBeLeftOver() {
        Doc doc = new Doc(new byte[0], 0);
        doc.failWrite = 1;
        doc.deleteFails = true;
        assertEquals(BackupRules.SAVE_LEFT_OVER, BackupWrite.run(doc, NEW, onTime()));
    }

    @Test
    public void anOlderFileIsKeptInMemoryAndPutBackWhenTheWriteFails() {
        Doc doc = new Doc(OLD.clone(), OLD.length);
        doc.failWrite = 1;
        assertEquals(BackupRules.SAVE_OLD_KEPT, BackupWrite.run(doc, NEW, onTime()));
        assertArrayEquals("the old bytes are back", OLD, doc.content);
        assertEquals("a file that held something is never deleted", 0, doc.deletes);
        assertEquals(2, doc.writes);
    }

    @Test
    public void anOlderFileWhoseReadBackIsShortIsPutBackToo() {
        Doc doc = new Doc(OLD.clone(), OLD.length);
        doc.shortWrite = 1;
        assertEquals(BackupRules.SAVE_OLD_KEPT, BackupWrite.run(doc, NEW, onTime()));
        assertArrayEquals(OLD, doc.content);
        assertEquals(0, doc.deletes);
    }

    @Test
    public void anOlderFileThatCannotBePutBackWholeMayBeDamagedAndIsStillNotDeleted() {
        Doc failsAgain = new Doc(OLD.clone(), OLD.length);
        failsAgain.failWrite = 1;
        failsAgain.shortWrite = 2;
        assertEquals(BackupRules.SAVE_OLD_DAMAGED, BackupWrite.run(failsAgain, NEW, onTime()));
        assertEquals(0, failsAgain.deletes);
        Doc throwsAgain = new Doc(OLD.clone(), OLD.length) {
            @Override
            public void write(byte[] bytes) throws IOException {
                writes++;
                throw new IOException("always");
            }
        };
        assertEquals(BackupRules.SAVE_OLD_DAMAGED, BackupWrite.run(throwsAgain, NEW, onTime()));
        assertEquals(0, throwsAgain.deletes);
    }

    @Test
    public void anOlderFileWithNoSizeIsStillKept() {
        Doc doc = new Doc(OLD.clone(), -1);
        doc.failWrite = 1;
        assertEquals(BackupRules.SAVE_OLD_KEPT, BackupWrite.run(doc, NEW, onTime()));
        assertArrayEquals(OLD, doc.content);
    }

    @Test
    public void aFileThatHoldsSomethingThatCannotBeReadIsNotWrittenOver() {
        // the size is not said and the read fails: not known, so not touched
        Doc unreadable = new Doc(OLD.clone(), -1);
        unreadable.readFails = true;
        assertEquals(BackupRules.SAVE_REFUSED, BackupWrite.run(unreadable, NEW, onTime()));
        assertEquals(0, unreadable.writes);
        assertEquals(0, unreadable.deletes);
        // the size says there is data and the read fails
        Doc sized = new Doc(OLD.clone(), OLD.length);
        sized.readFails = true;
        assertEquals(BackupRules.SAVE_REFUSED, BackupWrite.run(sized, NEW, onTime()));
        assertEquals(0, sized.writes + sized.deletes);
        assertArrayEquals(OLD, sized.content);
    }

    @Test
    public void aFileBiggerThanABackupCanBeIsNotWrittenOverOrDeleted() {
        byte[] big = new byte[BackupRules.MAX_BYTES + 1];
        Doc bySize = new Doc(big, big.length);
        assertEquals(BackupRules.SAVE_REFUSED, BackupWrite.run(bySize, NEW, onTime()));
        assertEquals("not even read", 0, bySize.reads);
        assertEquals(0, bySize.writes + bySize.deletes);
        // the size is not said, and the read finds more than it can keep
        Doc byRead = new Doc(big, -1);
        assertEquals(BackupRules.SAVE_REFUSED, BackupWrite.run(byRead, NEW, onTime()));
        assertEquals(0, byRead.writes + byRead.deletes);
    }

    @Test
    public void aRunThatIsLateGivesUpBeforeItTouchesTheFile() {
        Doc doc = new Doc(OLD.clone(), OLD.length);
        assertEquals(BackupRules.SAVE_TIMED_OUT, BackupWrite.run(doc, NEW, late()));
        assertEquals(0, doc.writes + doc.deletes);
        assertArrayEquals(OLD, doc.content);
    }

    @Test
    public void aWriteThatLandsAfterTheTimeIsUpUndoesItself() {
        // an older file: the late write is taken out and the old bytes are back
        BackupWrite.Deadline deadline = onTime();
        Doc old = new Doc(OLD.clone(), OLD.length);
        old.duringWrite = deadline::expire;
        assertEquals(BackupRules.SAVE_TIMED_OUT, BackupWrite.run(old, NEW, deadline));
        assertArrayEquals(OLD, old.content);
        assertEquals(0, old.deletes);
        // a new file: the late write is deleted again
        BackupWrite.Deadline deadline2 = onTime();
        Doc fresh = new Doc(new byte[0], 0);
        fresh.duringWrite = deadline2::expire;
        assertEquals(BackupRules.SAVE_TIMED_OUT, BackupWrite.run(fresh, NEW, deadline2));
        assertTrue(fresh.deleted);
    }

    @Test
    public void aWholeFileAndTheTimeRunningOutAreDecidedOnce() {
        // the time runs out after the file was written whole but before the job says so: it is too late, and undone, never "saved"
        BackupWrite.Deadline deadline = onTime();
        Doc doc = new Doc(OLD.clone(), OLD.length) {
            @Override
            public byte[] read(int max) throws IOException {
                byte[] r = super.read(max);
                if (writes == 1) {
                    deadline.expire();
                }
                return r;
            }
        };
        assertEquals(BackupRules.SAVE_TIMED_OUT, BackupWrite.run(doc, NEW, deadline));
        assertArrayEquals("the whole file was taken out again", OLD, doc.content);
        // the job settles first: the file is saved, and the watchdog finds out that it is too late to say otherwise
        BackupWrite.Deadline first = onTime();
        Doc fresh = new Doc(new byte[0], 0);
        assertEquals(BackupRules.SAVED, BackupWrite.run(fresh, NEW, first));
        assertFalse("the watchdog must not tell the page it took too long", first.expire());
        assertArrayEquals(NEW, fresh.content);
    }

    @Test
    public void aProviderThatSaysZeroForAFileWithDataDoesNotLoseIt() {
        Doc doc = new Doc(OLD.clone(), 0);
        doc.failWrite = 1;
        assertEquals(BackupRules.SAVE_OLD_KEPT, BackupWrite.run(doc, NEW, onTime()));
        assertArrayEquals(OLD, doc.content);
        assertEquals(0, doc.deletes);
        // the same document on a lost answer is not deleted
        Doc lost = new Doc(OLD.clone(), 0);
        assertFalse(BackupWrite.removeIfCertainlyEmpty(lost));
        assertEquals(0, lost.deletes);
        assertArrayEquals(OLD, lost.content);
        // and when its data cannot be read the save is refused, not run over it
        Doc unreadable = new Doc(OLD.clone(), 0);
        unreadable.readFails = true;
        assertEquals(BackupRules.SAVE_REFUSED, BackupWrite.run(unreadable, NEW, onTime()));
        assertEquals(0, unreadable.writes + unreadable.deletes);
        assertFalse(BackupWrite.removeIfCertainlyEmpty(unreadable));
        assertEquals(0, unreadable.deletes);
    }

    @Test
    public void aLostOrRefusedAnswerDeletesOnlyWhatIsCertainlyEmpty() {
        Doc empty = new Doc(new byte[0], 0);
        assertTrue(BackupWrite.removeIfCertainlyEmpty(empty));
        assertTrue(empty.deleted);
        for (long size : new long[] {OLD.length, 0, -1, -2, BackupRules.MAX_BYTES + 1L}) {
            Doc other = new Doc(OLD.clone(), size);
            assertFalse("size " + size, BackupWrite.removeIfCertainlyEmpty(other));
            assertEquals("size " + size, 0, other.deletes);
            assertArrayEquals(OLD, other.content);
        }
        Doc stuck = new Doc(new byte[0], 0);
        stuck.deleteFails = true;
        assertFalse(BackupWrite.removeIfCertainlyEmpty(stuck));
    }

    @Test
    public void aSecondJobOnAFileThatIsStillBusyDoesNotStartUnderTheFirst() {
        assertTrue(BackupWrite.claim("content://x/1"));
        assertFalse(BackupWrite.claim("content://x/1"));
        assertTrue("another file is free", BackupWrite.claim("content://x/2"));
        BackupWrite.release("content://x/1");
        assertTrue(BackupWrite.claim("content://x/1"));
        BackupWrite.release("content://x/1");
        BackupWrite.release("content://x/2");
    }
}
