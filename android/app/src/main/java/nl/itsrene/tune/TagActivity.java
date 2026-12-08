package nl.itsrene.tune;

import android.app.Activity;
import android.content.Intent;
import android.nfc.NdefMessage;
import android.nfc.NdefRecord;
import android.nfc.NfcAdapter;
import android.nfc.Tag;
import android.os.Build;
import android.os.Bundle;
import android.os.Parcelable;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;

/**
 * A tag with a profile on it was tapped (#145). The system starts this activity, so it must be exported, which means any app can start
 * it too: {@link TagIntent} only drops intents that are plainly not a tag (it can't prove one was tapped), and the Rust side checks the
 * link again, that the profile exists and that the room is one the app knows. It has no window and no Rust of its own: it hands the
 * link to {@link ProfileService}, in the player's process, so it works with the app closed. Nothing is logged but that a tag was read.
 */
public class TagActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            String link = linkOf(getIntent());
            if (link == null) {
                Log.w("sonostune", "a tag was ignored: not one of ours");
            } else {
                Log.i("sonostune", "a tag was tapped");
                ProfileService.start(this, ProfileService.TAG, link);
            }
        } catch (RuntimeException e) {
            // an intent with an extra we can't read is not a tag we can use
            Log.w("sonostune", "a tag could not be read: " + e.getClass().getSimpleName());
        }
        finish();
    }

    @SuppressWarnings("deprecation")
    private static String linkOf(Intent in) {
        if (in == null) {
            return null;
        }
        Tag tag = Build.VERSION.SDK_INT >= 33 ? in.getParcelableExtra(NfcAdapter.EXTRA_TAG, Tag.class) : (Tag) in.getParcelableExtra(NfcAdapter.EXTRA_TAG);
        Parcelable[] messages = in.getParcelableArrayExtra(NfcAdapter.EXTRA_NDEF_MESSAGES);
        List<String> uris = new ArrayList<>();
        if (messages != null && messages.length > 0 && messages[0] instanceof NdefMessage) {
            for (NdefRecord record : ((NdefMessage) messages[0]).getRecords()) {
                android.net.Uri uri = record.toUri();
                uris.add(uri == null ? null : uri.toString());
            }
        }
        return TagIntent.link(in.getAction(), tag != null, uris);
    }
}
