package nl.itsrene.tune;

import android.Manifest;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.media.AudioDeviceInfo;
import android.media.AudioManager;
import android.media.MicrophoneInfo;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;
import android.util.Pair;

import java.io.IOException;
import java.util.List;

/**
 * The phone's side of the microphone (#38): the permission question, the settings page, and the name of the input.
 * The rules are in {@link MicPermission} and {@link MicInput}. The Rust side calls these by name (android/src/phone.rs),
 * from the window's thread, and shows the words (src/app/phone_mic.rs). Nothing here records anything.
 */
final class MicAccess {
    private MicAccess() {}

    static final int REQUEST = 2;
    private static final String TAG = "sonostune";
    private static final String PREFS = "microphone";
    private static final String NOS = "nos";

    /** Volatile: {@link #facts} runs on a worker thread. */
    private static volatile MainActivity activity;
    /** In memory only: a question the system dropped (the process ended) must not leave this stuck. */
    private static volatile boolean asking;

    static void attach(MainActivity a) {
        activity = a;
    }

    static void detach(MainActivity a) {
        if (activity == a) {
            activity = null;
        }
    }

    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    /** A {@link MicPermission} number. */
    static int state() {
        MainActivity a = activity;
        if (a == null) {
            return MicPermission.NOT_ASKED;
        }
        boolean granted = a.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
        return MicPermission.state(granted, prefs(a).getInt(NOS, 0), asking);
    }

    /** Show the question, when the rules allow. Does nothing otherwise. */
    static void ask() {
        final MainActivity a = activity;
        if (a == null) {
            return;
        }
        if (!MicPermission.mayAsk(state())) {
            Log.i(TAG, "microphone: not asked (state " + state() + ")");
            return;
        }
        asking = true;
        Log.i(TAG, "microphone: asking");
        a.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                a.requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQUEST);
            }
        });
    }

    /** The question was turned down without an answer (an empty result: another question was up, or it was cancelled). It is not a no. */
    static void interrupted() {
        asking = false;
        Log.i(TAG, "microphone: the question got no answer, not counted");
    }

    /** The system's answer to the question (from MainActivity.onRequestPermissionsResult). */
    static void answered(MainActivity a, boolean granted) {
        asking = false;
        boolean canAskAgain = a.shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO);
        int nos = MicPermission.afterAnswer(prefs(a).getInt(NOS, 0), granted, canAskAgain);
        prefs(a).edit().putInt(NOS, nos).apply();
        Log.i(TAG, "microphone: answered, granted=" + granted + ", no's=" + nos);
    }

    /** The app's page in the phone's settings, where the microphone can be switched on after two no's. */
    static void openSettings() {
        final MainActivity a = activity;
        if (a == null) {
            return;
        }
        a.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                Intent intent = new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", a.getPackageName(), null));
                a.startActivity(intent);
            }
        });
    }

    /** "kind|name" of the microphone in use, see {@link MicInput#pick}; null when the phone lists none. */
    static String input() {
        MainActivity a = activity;
        if (a == null) {
            return null;
        }
        AudioManager audio = (AudioManager) a.getSystemService(Context.AUDIO_SERVICE);
        if (audio == null) {
            return null;
        }
        AudioDeviceInfo[] devices = audio.getDevices(AudioManager.GET_DEVICES_INPUTS);
        int[] types = new int[devices.length];
        String[] products = new String[devices.length];
        for (int i = 0; i < devices.length; i++) {
            types[i] = devices[i].getType();
            CharSequence name = devices[i].getProductName();
            products[i] = name == null ? "" : name.toString();
        }
        return MicInput.pick(types, products);
    }

    /**
     * What the phone's maker says about each microphone, a {@link MicFacts} line for each. It listens to nothing and needs no permission.
     * Null when the phone can't say (before Android 9, or an error).
     */
    static String facts() {
        MainActivity a = activity;
        if (a == null || Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            return null;
        }
        AudioManager audio = (AudioManager) a.getSystemService(Context.AUDIO_SERVICE);
        if (audio == null) {
            return null;
        }
        StringBuilder out = new StringBuilder();
        try {
            for (MicrophoneInfo mic : audio.getMicrophones()) {
                List<Pair<Float, Float>> curve = mic.getFrequencyResponse();
                float[] hz = new float[curve.size()];
                float[] db = new float[curve.size()];
                for (int i = 0; i < hz.length; i++) {
                    hz[i] = curve.get(i).first;
                    db[i] = curve.get(i).second;
                }
                out.append(MicFacts.line(mic.getLocation(), mic.getSensitivity(), mic.getMinSpl(), mic.getMaxSpl(), hz, db)).append('\n');
            }
        } catch (IOException | RuntimeException e) {
            Log.w(TAG, "microphone: the phone could not describe its microphones", e);
            return null;
        }
        return out.toString();
    }
}
