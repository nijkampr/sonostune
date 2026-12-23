package nl.itsrene.tune;

import java.io.IOException;
import java.util.HashSet;
import java.util.Set;
import java.util.function.BooleanSupplier;

/**
 * Writing a backup into the document the picker gave (#280), with no Android classes in it, so a plain JVM runs the whole flow against a
 * stand-in document. The picker can give a file that already holds something (the system asks "replace?" and the person said yes),
 * so the rules are:
 *
 * <ul>
 *   <li>Before anything is written, find out what is there: the size, and a capped read of it. What is there (up to
 *       {@link BackupRules#MAX_BYTES}) is kept in memory. If something is there that cannot be read, or is bigger than that, nothing is
 *       written to it ({@link BackupRules#SAVE_REFUSED}).
 *   <li>A document that held something is never deleted. When the write fails, the old bytes are written back and read again. A document
 *       that was certainly empty (a new one) is deleted when the write fails.
 *   <li>Nothing is called saved unless the bytes read back are the bytes written.
 *   <li>A late job (the picker's time was up and the page was told so) gives up before it touches the document, or undoes what it did.
 * </ul>
 */
final class BackupWrite {
    /** One document, as far as a backup needs it. Each call may throw, take long or answer with nonsense: the provider is another app. */
    interface Document {
        /** What the provider says the size is, or -1 when it does not say. */
        long size() throws IOException;

        /** At most {@code max} bytes of what is there, or null when there is more. */
        byte[] read(int max) throws IOException;

        /** Replace what is there with these bytes (truncating), and close it. */
        void write(byte[] bytes) throws IOException;

        /** Delete the document. True when it is gone. */
        boolean delete();
    }

    /** The documents a job is busy with. A job that hung holds its document, so a second pick of it does not start under the first. */
    private static final Set<String> BUSY = new HashSet<>();

    private BackupWrite() {}

    /** Claim a document for a job. False when an earlier job on it has not returned. */
    static boolean claim(String key) {
        synchronized (BUSY) {
            return BUSY.add(key);
        }
    }

    static void release(String key) {
        synchronized (BUSY) {
            BUSY.remove(key);
        }
    }

    /**
     * Write {@code bytes} into the document. Gives the {@link BackupRules} state to finish the request with: {@link BackupRules#SAVED}
     * only when the bytes read back are the bytes written, and otherwise one of the "not saved" states, which say what is left there.
     * {@code late} says the time is up: the page was told already, so the answer of a late run is not used.
     */
    static int run(Document doc, byte[] bytes, BooleanSupplier late) {
        long size = sizeOf(doc);
        byte[] held = null;
        if (size != 0 && size <= BackupRules.MAX_BYTES) {
            try {
                held = doc.read(BackupRules.MAX_BYTES);
            } catch (IOException | RuntimeException e) {
                held = null;
            }
        }
        int old = BackupRules.oldContent(size, held);
        if (old == BackupRules.OLD_UNKNOWN) {
            return BackupRules.SAVE_REFUSED;
        }
        if (late.getAsBoolean()) {
            return BackupRules.SAVE_TIMED_OUT;
        }
        boolean whole;
        try {
            doc.write(bytes);
            whole = BackupRules.wroteWhole(bytes, doc.read(BackupRules.MAX_BYTES));
        } catch (IOException | RuntimeException e) {
            whole = false;
        }
        if (whole && !late.getAsBoolean()) {
            return BackupRules.SAVED;
        }
        boolean cleaned = old == BackupRules.OLD_EMPTY ? deleteQuietly(doc) : putBack(doc, held);
        return late.getAsBoolean() ? BackupRules.SAVE_TIMED_OUT : BackupRules.afterFailedWrite(old, cleaned);
    }

    /** A document nobody has a request for (a lost or refused answer): deleted only when it is certainly empty. True when it was deleted. */
    static boolean removeIfCertainlyEmpty(Document doc) {
        return BackupRules.mayDelete(sizeOf(doc)) && deleteQuietly(doc);
    }

    private static long sizeOf(Document doc) {
        try {
            return doc.size();
        } catch (IOException | RuntimeException e) {
            return -1;
        }
    }

    private static boolean deleteQuietly(Document doc) {
        try {
            return doc.delete();
        } catch (RuntimeException e) {
            return false;
        }
    }

    /** Write the old bytes again and read them back: true only when they are whole. */
    private static boolean putBack(Document doc, byte[] held) {
        try {
            doc.write(held);
            return BackupRules.wroteWhole(held, doc.read(BackupRules.MAX_BYTES));
        } catch (IOException | RuntimeException e) {
            return false;
        }
    }
}
