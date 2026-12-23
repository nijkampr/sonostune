package nl.itsrene.tune;

import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.util.Log;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * The phone's own file picker for a backup (#280): "save as" (ACTION_CREATE_DOCUMENT) and "open" (ACTION_OPEN_DOCUMENT). The system's
 * picker needs no storage permission: the person picks the place, and we get an address for that one file. The decisions are in
 * {@link BackupRules} and {@link BackupSlot}; this is the glue to Android.
 *
 * <p>The window's process asks (from Rust, through {@link Bridge}) and polls. The answer of the picker comes to
 * {@link MainActivity#onActivityResult}. If the app was ended while the picker was open, the answer lands in a new process that has no
 * request: it is {@link BackupRules#LOST}, and a document the picker created for it is deleted again only when it is certainly empty (its size is known and 0).
 *
 * <p>Nothing is logged but fixed lines: no address, no name, no text of a backup, and nothing a speaker said.
 */
final class BackupPicker {
    static final int REQUEST_SAVE = 4;
    static final int REQUEST_OPEN = 5;

    private static final BackupSlot SLOT = new BackupSlot();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private BackupPicker() {}

    /** Start "save as" with this suggested name, to write {@code text} into the place the person picks. False when it cannot start. */
    static boolean beginSave(String name, String text) {
        if (BackupRules.encode(text) == null || name == null || name.isEmpty()) {
            return false;
        }
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("text/plain").putExtra(Intent.EXTRA_TITLE, name);
        return begin(BackupSlot.SAVE, text, intent, REQUEST_SAVE);
    }

    /** Open the picker to choose a file to read. False when it could not open. */
    static boolean beginOpen() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
        return begin(BackupSlot.OPEN, null, intent, REQUEST_OPEN);
    }

    private static boolean begin(int kind, String held, Intent intent, int request) {
        MainActivity window = MainActivity.window();
        if (window == null || !SLOT.begin(kind, held)) {
            return false;
        }
        long mine = SLOT.number();
        // the picker starts on the window's own thread. Nothing waits for it here: this may be called from the window's frame, and a
        // picker that does not open is an answer like any other, which the page hears when it asks
        window.runOnUiThread(() -> {
            try {
                window.startActivityForResult(intent, request);
            } catch (RuntimeException e) {
                Log.w("sonostune", "the file picker did not open");
                SLOT.finish(mine, BackupRules.NO_PICKER, null);
            }
        });
        return true;
    }

    /** A {@link BackupRules} number. A final answer is given once. */
    static int state() {
        return SLOT.take(SystemClock.elapsedRealtime());
    }

    /** The text of the file that was read, once. */
    static String text() {
        return SLOT.takeText();
    }

    /** The picker's answer, from the window's {@code onActivityResult}. */
    static void onResult(MainActivity window, int request, int result, Intent data) {
        if (request != REQUEST_SAVE && request != REQUEST_OPEN) {
            return;
        }
        boolean forSave = request == REQUEST_SAVE;
        Uri uri = data == null ? null : data.getData();
        boolean picked = result == MainActivity.RESULT_OK && uri != null;
        ContentResolver resolver = window.getContentResolver();
        int kind = SLOT.kind();
        if (kind != (forSave ? BackupSlot.SAVE : BackupSlot.OPEN)) {
            // nobody in this run of the app asked: the app was ended and started again while the picker was open
            Log.i("sonostune", "a file picker answered a request this run did not make");
            if (forSave && picked) {
                removeIfCertainlyEmpty(resolver, uri);
            }
            SLOT.lost(SystemClock.elapsedRealtime());
            return;
        }
        long mine = SLOT.number();
        boolean ok = picked && BackupRules.addressAllowed(uri.toString(), window.getPackageName());
        int next = BackupRules.afterPicker(forSave, picked, ok);
        if (next != BackupRules.WAITING) {
            // nothing is written to a place that is refused. What the picker made for it goes only when it is certainly empty
            if (picked && forSave) {
                removeIfCertainlyEmpty(resolver, uri);
            }
            SLOT.finish(mine, next, null);
            return;
        }
        String held = SLOT.held();
        int timedOut = forSave ? BackupRules.SAVE_TIMED_OUT : BackupRules.UNREADABLE;
        // a read or a write that hangs (a provider that never answers) must not keep the page waiting for ever. A late run gives up before it
        // touches the file, or undoes what it did (BackupWrite), and has a thread of its own, so the next pick is not held up by it
        BackupWrite.Deadline deadline = new BackupWrite.Deadline();
        Runnable watchdog = () -> {
            // when the job has already settled as saved, it gives the answer itself
            if (deadline.expire()) {
                SLOT.finish(mine, timedOut, null);
            }
        };
        MAIN.postDelayed(watchdog, BackupRules.WORK_LIMIT_MILLIS);
        String key = uri.toString();
        Thread job = new Thread(() -> {
            if (forSave) {
                int state;
                if (!BackupWrite.claim(key)) {
                    // an earlier job on this very file has not come back
                    state = BackupRules.SAVE_TIMED_OUT;
                } else {
                    try {
                        state = BackupWrite.run(new ResolverDocument(resolver, uri), BackupRules.encode(held), deadline);
                    } finally {
                        BackupWrite.release(key);
                    }
                }
                MAIN.removeCallbacks(watchdog);
                SLOT.finish(mine, state, null);
            } else {
                BackupRules.Read read = read(resolver, uri);
                MAIN.removeCallbacks(watchdog);
                SLOT.finish(mine, read.state, read.text);
            }
        }, "backup-file");
        job.setDaemon(true);
        job.start();
    }

    private static BackupRules.Read read(ContentResolver resolver, Uri uri) {
        try (InputStream in = resolver.openInputStream(uri)) {
            return BackupRules.read(in);
        } catch (Exception e) {
            return new BackupRules.Read(BackupRules.UNREADABLE, null);
        }
    }

    /** Delete a document nobody has a request for, on a thread of its own, and only when it is certainly empty. */
    private static void removeIfCertainlyEmpty(ContentResolver resolver, Uri uri) {
        Thread t = new Thread(() -> {
            if (!BackupWrite.removeIfCertainlyEmpty(new ResolverDocument(resolver, uri))) {
                Log.i("sonostune", "a file the picker made was left as it is");
            }
        }, "backup-file");
        t.setDaemon(true);
        t.start();
    }

    /** The picker's document, through the content resolver. */
    private static final class ResolverDocument implements BackupWrite.Document {
        private final ContentResolver resolver;
        private final Uri uri;

        ResolverDocument(ContentResolver resolver, Uri uri) {
            this.resolver = resolver;
            this.uri = uri;
        }

        @Override
        public long size() throws IOException {
            try (Cursor cursor = resolver.query(uri, new String[] {OpenableColumns.SIZE}, null, null, null)) {
                if (cursor == null || !cursor.moveToFirst() || cursor.isNull(0)) {
                    return -1;
                }
                return cursor.getLong(0);
            } catch (RuntimeException e) {
                throw new IOException("size");
            }
        }

        @Override
        public byte[] read(int max) throws IOException {
            try (InputStream in = resolver.openInputStream(uri)) {
                if (in == null) {
                    throw new IOException("no stream");
                }
                return BackupRules.readCapped(in, max);
            }
        }

        @Override
        public void write(byte[] bytes) throws IOException {
            try (OutputStream out = resolver.openOutputStream(uri, "wt")) {
                if (out == null) {
                    throw new IOException("no stream");
                }
                out.write(bytes);
                out.flush();
            }
        }

        @Override
        public boolean delete() {
            try {
                return DocumentsContract.deleteDocument(resolver, uri);
            } catch (Exception e) {
                return false;
            }
        }
    }
}
