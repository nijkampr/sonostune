package nl.itsrene.tune;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.util.Log;

/**
 * The entry for the long-press shortcuts on the app icon (#145). Not exported: the launcher starts a shortcut as this app, and no other
 * app can start this activity. It has no window and no Rust of its own: it hands the profile's name to {@link ProfileService}, in the
 * player's process, so it works with the app closed. The Rust side checks that the profile exists before it asks any speaker.
 */
public class ProfileActivity extends Activity {
    /** The action of a shortcut's intent. */
    static final String ACTION = "nl.itsrene.tune.APPLY_PROFILE";
    static final String EXTRA_PROFILE = "profile";

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            Intent in = getIntent();
            String name = in == null || !ACTION.equals(in.getAction()) ? null : in.getStringExtra(EXTRA_PROFILE);
            if (name != null && !name.isEmpty() && name.length() <= 80) {
                ProfileService.start(this, ProfileService.SHORTCUT, name);
            }
        } catch (RuntimeException e) {
            Log.w("sonostune", "a shortcut could not be read: " + e.getClass().getSimpleName());
        }
        finish();
    }
}
