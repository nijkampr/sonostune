package nl.itsrene.tune;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/**
 * The choices of the backup page (#280) that need no Android classes, so a plain JVM tests them. The state numbers are the ones the Rust
 * side reads (src/app/phone_backup.rs, {@code State::from_code}).
 *
 * <p>A file the person picks is not trusted. It is read up to {@link #MAX_BYTES} and no more, it has to be UTF-8, and what comes out is
 * only text: Rust checks it again and parses it as strictly as a file on a computer. No path or name of the file goes to Rust.
 */
final class BackupRules {
    /** No request, or one that was forgotten. */
    static final int IDLE = 0;
    /** The picker is open, or the file is being read or written. */
    static final int WAITING = 1;
    static final int SAVED = 2;
    static final int READ = 3;
    static final int CANCELLED = 4;
    static final int TOO_BIG = 5;
    static final int UNREADABLE = 6;
    static final int SAVE_FAILED = 7;
    /** An answer came from a picker that this run of the app did not open. */
    static final int LOST = 8;

    /** The most a backup file may hold: the same as {@code domain::backup::MAX_BYTES} (1 MiB). */
    static final int MAX_BYTES = 1048576;

    /** How long a read or a write may take once the person has picked a place. */
    static final long WORK_LIMIT_MILLIS = 30000;

    /** A {@link #LOST} answer nobody asked for within this time is dropped: it would show up later, far from what the person did. */
    static final long LOST_STAYS_MILLIS = 120000;

    private BackupRules() {}

    /** What a read gave: a state, and the text when the state is {@link #READ}. */
    static final class Read {
        final int state;
        final String text;

        Read(int state, String text) {
            this.state = state;
            this.text = text;
        }
    }

    /**
     * Read the file the person picked: at most {@link #MAX_BYTES}, as strict UTF-8. More than that is {@link #TOO_BIG} (the rest is never
     * read), bytes that are not text are {@link #UNREADABLE}, and so is a stream that fails halfway.
     */
    static Read read(InputStream in) {
        if (in == null) {
            return new Read(UNREADABLE, null);
        }
        try {
            byte[] bytes = readCapped(in, MAX_BYTES);
            if (bytes == null) {
                return new Read(TOO_BIG, null);
            }
            String text = decode(bytes);
            return text == null ? new Read(UNREADABLE, null) : new Read(READ, text);
        } catch (IOException | RuntimeException e) {
            return new Read(UNREADABLE, null);
        }
    }

    /** Up to {@code max} bytes of the stream, or null when there is more. At most {@code max + 1} bytes are ever taken in. */
    static byte[] readCapped(InputStream in, int max) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream(Math.min(max, 8192));
        byte[] buffer = new byte[8192];
        int total = 0;
        while (true) {
            int n = in.read(buffer, 0, Math.min(buffer.length, max + 1 - total));
            if (n < 0) {
                return out.toByteArray();
            }
            total += n;
            if (total > max) {
                return null;
            }
            out.write(buffer, 0, n);
        }
    }

    /** The bytes as UTF-8 text, or null when they are not: a wrong byte is never swapped for a replacement character. */
    static String decode(byte[] bytes) {
        try {
            return StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT).onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(bytes)).toString();
        } catch (CharacterCodingException e) {
            return null;
        }
    }

    /** The bytes of the text that is written, or null when it is more than a backup can be. */
    static byte[] encode(String text) {
        if (text == null) {
            return null;
        }
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        return bytes.length > MAX_BYTES ? null : bytes;
    }

    /** Was the file written whole? The bytes read back from the place the person chose must be the bytes that were written. */
    static boolean wroteWhole(byte[] written, byte[] readBack) {
        return written != null && readBack != null && Arrays.equals(written, readBack);
    }

    /**
     * Is this a place the picker may give us? Only a content address, and not one of our own provider: an address from our own app
     * (the share target, a cached file) is never read or written as a backup.
     */
    static boolean addressAllowed(String uri, String packageName) {
        return uri != null && uri.regionMatches(true, 0, "content://", 0, 10) && !ShareIntent.isOwn(uri, ShareIntent.OWN_PACKAGE) && !ShareIntent.isOwn(uri, packageName);
    }

    /** What an answer from the picker means for a request of this kind: gives the state to finish with, or {@link #WAITING} to go on and read or write. */
    static int afterPicker(boolean forSave, boolean pickedSomething, boolean addressOk) {
        if (!pickedSomething) {
            return CANCELLED;
        }
        if (!addressOk) {
            return forSave ? SAVE_FAILED : UNREADABLE;
        }
        return WAITING;
    }
}
