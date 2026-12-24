package nl.itsrene.tune;

import android.app.Activity;
import android.nfc.FormatException;
import android.nfc.NdefMessage;
import android.nfc.NdefRecord;
import android.nfc.NfcAdapter;
import android.nfc.Tag;
import android.nfc.tech.Ndef;
import android.nfc.tech.MifareUltralight;
import android.nfc.tech.NdefFormatable;
import android.util.Log;

import java.io.IOException;

/**
 * Writes a profile to an NFC tag (#145), for the window. The window asks ({@link #write}) with the link it made (src/app/tag.rs); this waits for a
 * tag only while the window is in front (reader mode is switched off when it is not), writes a message with the link first and the app's
 * own record last (so the phone opens sonostune for a tag it has no better answer for), and says how it went as a number the Rust side reads
 * ({@link #state}, the numbers of {@code Writing} in src/app/tag.rs). Nothing but the link is written: no address, no unit id.
 */
final class TagWriter {
    private TagWriter() {}

    static final int IDLE = 0;
    static final int WAITING = 1;
    static final int DONE = 2;
    static final int TOO_SMALL = 3;
    static final int LOCKED = 4;
    static final int FAILED = 5;
    static final int OFF = 6;
    static final int MISSING = 7;
    static final int OCCUPIED = 8;

    private static volatile int state = IDLE;

    private static NfcAdapter adapter(Activity a) {
        return a == null ? null : NfcAdapter.getDefaultAdapter(a);
    }

    /** What the window shows now. A phone with no NFC is {@link #MISSING}, which hides the whole section. */
    static int state() {
        Activity a = MainActivity.window();
        NfcAdapter nfc = adapter(a);
        if (nfc == null) {
            return MISSING;
        }
        if (!nfc.isEnabled()) {
            return OFF;
        }
        return state;
    }

    /** Wait for a tag and write {@code link} to it. */
    static void write(final String link) {
        final MainActivity a = MainActivity.window();
        if (a == null || link == null) {
            return;
        }
        // at once, not on the main thread's turn: the window must never draw the answer of the last write for this one
        state = WAITING;
        a.runOnUiThread(() -> {
            NfcAdapter nfc = adapter(a);
            if (nfc == null || !nfc.isEnabled()) {
                state = IDLE;
                return;
            }
            try {
                nfc.enableReaderMode(a, tag -> onTag(a, nfc, tag, link),
                    NfcAdapter.FLAG_READER_NFC_A | NfcAdapter.FLAG_READER_NFC_B | NfcAdapter.FLAG_READER_NFC_F | NfcAdapter.FLAG_READER_NFC_V | NfcAdapter.FLAG_READER_NO_PLATFORM_SOUNDS, null);
            } catch (RuntimeException e) {
                state = FAILED;
            }
        });
    }

    /** Stop waiting (the person cancelled, or the window left the screen). A finished write keeps its answer until the next one. */
    static void cancel() {
        final MainActivity a = MainActivity.window();
        if (state == WAITING) {
            state = IDLE;
        }
        stopReading(a);
    }

    /** The window leaves the screen: reader mode must not stay on. */
    static void stop(Activity a) {
        if (state == WAITING) {
            state = IDLE;
        }
        stopReading(a);
    }

    private static void stopReading(final Activity a) {
        NfcAdapter nfc = adapter(a);
        if (nfc == null) {
            return;
        }
        try {
            a.runOnUiThread(() -> {
                try {
                    nfc.disableReaderMode(a);
                } catch (RuntimeException e) {
                    // the activity is going away: nothing is left to switch off
                }
            });
        } catch (RuntimeException e) {
            // same
        }
    }

    /** A tag was held against the phone. Runs on the system's own thread. */
    private static void onTag(Activity a, NfcAdapter nfc, Tag tag, String link) {
        int result = FAILED;
        Ndef ndef = null;
        NdefFormatable formatable = null;
        try {
            NdefMessage message = new NdefMessage(NdefRecord.createUri(link), NdefRecord.createApplicationRecord(a.getPackageName()));
            ndef = Ndef.get(tag);
            if (ndef != null) {
                ndef.connect();
                if (!ndef.isWritable()) {
                    result = LOCKED;
                } else if (!overwritable(ndef.getNdefMessage())) {
                    // someone else's data: never written over
                    result = OCCUPIED;
                } else if (ndef.getMaxSize() < message.toByteArray().length) {
                    result = TOO_SMALL;
                } else {
                    ndef.writeNdefMessage(message);
                    result = DONE;
                }
            } else {
                // a tag with no message yet: it is formatted with ours only when it can be seen to be empty (a card used for something else has no message either)
                formatable = NdefFormatable.get(tag);
                if (formatable == null) {
                    result = LOCKED;
                } else if (!TagIntent.blankPages(userPages(tag))) {
                    result = OCCUPIED;
                } else {
                    formatable.connect();
                    formatable.format(message);
                    result = DONE;
                }
            }
        } catch (IOException | FormatException | RuntimeException e) {
            // the tag was lost halfway, or refused: the address is not logged
            Log.w("sonostune", "a tag could not be written: " + e.getClass().getSimpleName());
            result = FAILED;
        } finally {
            close(ndef, formatable);
        }
        state = result;
        stopReading(a);
    }

    /**
     * The pages that formatting writes over on a MIFARE Ultralight or NTAG (page 3, the capability page, to page 10), or null when they can't be read.
     * Android connects one technology of a tag at a time, so this one is closed again before the formatter connects. A MIFARE Classic card keeps its
     * blocks behind keys we don't have, so it has no Ultralight technology and gives null: it is never formatted.
     */
    private static byte[] userPages(Tag tag) {
        MifareUltralight ultralight = MifareUltralight.get(tag);
        if (ultralight == null) {
            return null;
        }
        try {
            ultralight.connect();
            byte[] first = ultralight.readPages(3);
            byte[] second = ultralight.readPages(7);
            byte[] both = new byte[first.length + second.length];
            System.arraycopy(first, 0, both, 0, first.length);
            System.arraycopy(second, 0, both, first.length, second.length);
            return both;
        } catch (IOException | RuntimeException e) {
            return null;
        } finally {
            try {
                ultralight.close();
            } catch (IOException | RuntimeException e) {
                // closing a tag that is gone is fine
            }
        }
    }

    /** A blank tag, or one that holds a link of ours, may be written. Anything else is somebody's data. */
    private static boolean overwritable(NdefMessage existing) {
        NdefRecord[] records = existing == null ? null : existing.getRecords();
        boolean blank = records == null || records.length == 0 || (records.length == 1 && records[0].getTnf() == NdefRecord.TNF_EMPTY);
        if (blank) {
            return true;
        }
        android.net.Uri uri = records[0].toUri();
        return TagIntent.overwritable(false, uri == null ? null : uri.toString());
    }

    private static void close(Ndef ndef, NdefFormatable formatable) {
        try {
            if (ndef != null) {
                ndef.close();
            }
            if (formatable != null) {
                formatable.close();
            }
        } catch (IOException | RuntimeException e) {
            // closing a tag that is gone is fine
        }
    }
}
