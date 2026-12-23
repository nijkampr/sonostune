package nl.itsrene.tune;

import android.content.ContentResolver;
import android.content.Intent;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.util.Log;

import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

/**
 * The phone's own file picker for a backup (#280): "save as" (ACTION_CREATE_DOCUMENT) and "open" (ACTION_OPEN_DOCUMENT). The system's
 * picker needs no storage permission: the person picks the place, and we get an address for that one file. The decisions are in
 * {@link BackupRules} and {@link BackupSlot}; this is the glue to Android.
 *
 * <p>The window's process asks (from Rust, through {@link Bridge}) and polls. The answer of the picker comes to
 * {@link MainActivity#onActivityResult}. If the app was ended while the picker was open, the answer lands in a new process that has no
 * request: it is {@link BackupRules#LOST}, and a document the picker created for it is deleted again (it is empty).
 *
 * <p>Nothing is logged but fixed lines: no address, no name, no text of a backup, and nothing a speaker said.
 */
final class BackupPicker {
    static final int REQUEST_SAVE = 4;
    static final int REQUEST_OPEN = 5;

    private static final BackupSlot SLOT = new BackupSlot();
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private BackupPicker() {}

    /** Open "save as" with this suggested name, to write {@code text} into the place the person picks. False when it could not open. */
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
        // the picker starts on the window's own thread; this is called from the Rust worker, which waits a moment to hear whether it did
        CountDownLatch done = new CountDownLatch(1);
        AtomicBoolean started = new AtomicBoolean();
        AtomicBoolean giveUp = new AtomicBoolean();
        window.runOnUiThread(() -> {
            try {
                if (!giveUp.get()) {
                    window.startActivityForResult(intent, request);
                    started.set(true);
                }
            } catch (RuntimeException e) {
                Log.w("sonostune", "the file picker did not open");
            }
            done.countDown();
        });
        boolean answered = false;
        try {
            answered = done.await(3, TimeUnit.SECONDS);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        if (!answered || !started.get()) {
            giveUp.set(true);
            SLOT.finish(mine, BackupRules.IDLE, null);
            return false;
        }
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
        int kind = SLOT.kind();
        if (kind != (forSave ? BackupSlot.SAVE : BackupSlot.OPEN)) {
            // nobody in this run of the app asked: the app was ended and started again while the picker was open
            Log.i("sonostune", "a file picker answered a request this run did not make");
            if (forSave && picked) {
                removeEmpty(window.getContentResolver(), uri);
            }
            SLOT.lost(SystemClock.elapsedRealtime());
            return;
        }
        long mine = SLOT.number();
        boolean ok = picked && BackupRules.addressAllowed(uri.toString(), window.getPackageName());
        int next = BackupRules.afterPicker(forSave, picked, ok);
        if (next != BackupRules.WAITING) {
            if (picked && forSave) {
                removeEmpty(window.getContentResolver(), uri);
            }
            SLOT.finish(mine, next, null);
            return;
        }
        ContentResolver resolver = window.getContentResolver();
        String held = SLOT.held();
        int failed = forSave ? BackupRules.SAVE_FAILED : BackupRules.UNREADABLE;
        // a read or a write that hangs (a provider that never answers) must not keep the page waiting for ever
        MAIN.postDelayed(() -> SLOT.finish(mine, failed, null), BackupRules.WORK_LIMIT_MILLIS);
        IO.execute(() -> {
            if (forSave) {
                SLOT.finish(mine, write(resolver, uri, held) ? BackupRules.SAVED : BackupRules.SAVE_FAILED, null);
            } else {
                BackupRules.Read read = read(resolver, uri);
                SLOT.finish(mine, read.state, read.text);
            }
        });
    }

    private static BackupRules.Read read(ContentResolver resolver, Uri uri) {
        try (InputStream in = resolver.openInputStream(uri)) {
            return BackupRules.read(in);
        } catch (Exception e) {
            return new BackupRules.Read(BackupRules.UNREADABLE, null);
        }
    }

    /**
     * Write the text, read it back and compare. A file that did not come out whole is deleted again, so nothing that looks like a
     * backup but is not stays behind. True only when the bytes read back are the bytes written.
     */
    private static boolean write(ContentResolver resolver, Uri uri, String text) {
        byte[] bytes = BackupRules.encode(text);
        boolean whole = false;
        if (bytes != null) {
            try {
                try (OutputStream out = resolver.openOutputStream(uri, "wt")) {
                    if (out == null) {
                        throw new java.io.IOException("no stream");
                    }
                    out.write(bytes);
                    out.flush();
                }
                try (InputStream in = resolver.openInputStream(uri)) {
                    whole = in != null && BackupRules.wroteWhole(bytes, BackupRules.readCapped(in, BackupRules.MAX_BYTES));
                }
            } catch (Exception e) {
                whole = false;
            }
        }
        if (!whole) {
            removeEmpty(resolver, uri);
        }
        return whole;
    }

    /** Delete a document that is empty or not whole. A provider that cannot delete it leaves it: nothing more can be done. */
    private static void removeEmpty(ContentResolver resolver, Uri uri) {
        IO.execute(() -> {
            try {
                DocumentsContract.deleteDocument(resolver, uri);
            } catch (Exception e) {
                Log.w("sonostune", "a backup file that was not whole could not be deleted");
            }
        });
    }
}
