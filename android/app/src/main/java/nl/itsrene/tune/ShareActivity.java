package nl.itsrene.tune;

import android.app.Activity;
import android.content.ClipData;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;

/**
 * The share menu's entry for sonostune (#41), and the entry for the link in a profile's QR code (#213). It has no window and no Rust: it hands what was sent on to {@link MainActivity},
 * which is the only activity that may run the window (there is one window and one event loop per process), and closes.
 * The permission to read a shared file goes along with the forwarded intent. Nothing is played here; the window asks which
 * room and waits for a yes. Anything can be sent to this activity, so only the type, the text and the files are passed on, nothing else.
 */
public class ShareActivity extends Activity {
    /** Extra that says "this came through the share entry". */
    static final String EXTRA_VIA = "nl.itsrene.tune.VIA_SHARE";
    /**
     * Made when this process starts. MainActivity and this activity run in the same process, so MainActivity can check it, and
     * another app, which can send MainActivity any intent it likes, can't know it.
     */
    static final String VIA = java.util.UUID.randomUUID().toString();

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            forward(getIntent());
        } catch (RuntimeException e) {
            // an intent with an extra we can't read: not a share we can use. The address of what was shared is not logged.
            Log.w("sonostune", "a share could not be read: " + e.getClass().getSimpleName());
        }
        finish();
    }

    private void forward(Intent in) {
        if (in == null) {
            return;
        }
        if (Intent.ACTION_VIEW.equals(in.getAction())) {
            // the link in a code made by "export --qr" (#213): handed on as a shared text, which the window answers with a question before it saves
            String link = ShareIntent.profileLink(in.getAction(), in.getDataString());
            if (link != null) {
                start(new Intent(this, MainActivity.class).setAction(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link));
            } else {
                // not a profile link: nothing is passed on. The address is not logged, it is the sender's.
                Log.i("sonostune", "a link was opened that is not a profile link, ignored");
            }
            return;
        }
        if (!Intent.ACTION_SEND.equals(in.getAction())) {
            return;
        }
        Intent out = new Intent(this, MainActivity.class).setAction(Intent.ACTION_SEND).setType(in.getType());
        CharSequence text = in.getCharSequenceExtra(Intent.EXTRA_TEXT);
        if (text != null) {
            String shared = text.toString();
            out.putExtra(Intent.EXTRA_TEXT, shared.length() > ShareIntent.MAX_TEXT ? shared.substring(0, ShareIntent.MAX_TEXT) : shared);
        }
        ClipData clip = in.getClipData();
        if (clip != null) {
            out.setClipData(clip);
        }
        start(out);
    }

    private void start(Intent out) {
        out.putExtra(EXTRA_VIA, VIA);
        // the window is already open in its own task: that one comes forward (onNewIntent), not a second one
        out.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        startActivity(out);
    }
}
