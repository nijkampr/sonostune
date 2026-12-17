package nl.itsrene.tune;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;

/**
 * The phone's clipboard for the window's text boxes (#311), called by the Rust side from the window's thread. The window library has no
 * clipboard on Android. Android tells the person each time an app reads the clipboard, so a clip is read only when the person asked to
 * paste. Nothing copied or pasted is ever logged.
 */
final class TextClipboard {
    private TextClipboard() {}

    private static ClipboardManager manager() {
        MainActivity window = MainActivity.window();
        if (window == null) {
            return null;
        }
        return (ClipboardManager) window.getApplicationContext().getSystemService(Context.CLIPBOARD_SERVICE);
    }

    /** Put the text on the clipboard. True only when the phone took it: the window says "copied" on that, and a cut removes text on that. */
    static boolean copy(String text) {
        ClipboardManager clipboard = manager();
        if (clipboard == null || text == null || text.isEmpty()) {
            return false;
        }
        try {
            clipboard.setPrimaryClip(ClipData.newPlainText("sonostune", text));
            return true;
        } catch (RuntimeException e) {
            android.util.Log.w("sonostune", "the clipboard did not take the text");
            return false;
        }
    }

    private static String[] mimeTypes(ClipData clip) {
        android.content.ClipDescription description = clip.getDescription();
        String[] types = new String[description.getMimeTypeCount()];
        for (int i = 0; i < types.length; i++) {
            types[i] = description.getMimeType(i);
        }
        return types;
    }

    /** The text on the clipboard, cut to what a box takes (see {@link ClipRules}); null when there is none. */
    static String paste() {
        ClipboardManager clipboard = manager();
        if (clipboard == null) {
            return null;
        }
        try {
            ClipData clip = clipboard.getPrimaryClip();
            if (clip == null || clip.getItemCount() == 0 || !ClipRules.isText(mimeTypes(clip))) {
                return null;
            }
            // the item's own text, not coerceToText: that gives a picture's content:// address. Cut here, before it crosses to Rust.
            return ClipRules.tidy(clip.getItemAt(0).getText(), ClipRules.LONGEST);
        } catch (RuntimeException e) {
            // a clip the phone would not hand over (another user's, or one that went away): there is nothing to paste
            android.util.Log.w("sonostune", "the clipboard could not be read");
            return null;
        }
    }
}
