package nl.itsrene.tune;

import android.content.Context;
import android.content.Intent;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.speech.tts.TextToSpeech;
import android.speech.tts.UtteranceProgressListener;
import android.util.Log;

import java.io.File;
import java.util.Locale;

/**
 * Say something (#307): the phone's own text to speech writes a message into a sound file, and the Rust side then announces that file
 * the way a computer does. One message at a time. The window's process only. The text is never logged.
 *
 * <p>The Rust side calls {@link #begin}, asks {@link #state} until it is not {@link SpeechRules#WORKING}, and calls {@link #cancel}
 * (which also lets go of the engine after a good run). {@link #awake} keeps the phone's processor and Wi-Fi from sleeping while the
 * speaker fetches the file and the music is put back with the screen off.
 */
final class Speech {
    private static final String TAG = "sonostune";
    /** Whatever the Rust side does, the locks go after this long. A message and its put-back take well under a minute. */
    private static final long LOCKS_MAX_MS = 3 * 60 * 1000L;

    private static final Object LOCK = new Object();
    private static Context context;
    private static TextToSpeech tts;
    /** The number of the current run: a late answer of an earlier one (the engine ends after a cancel) is ignored. */
    private static int run;
    private static volatile int state = SpeechRules.FAILED;

    private static PowerManager.WakeLock wake;
    private static WifiManager.WifiLock wifi;
    private static final Handler HANDLER = new Handler(Looper.getMainLooper());
    private static final Runnable LET_GO = new Runnable() {
        @Override
        public void run() {
            awake(false);
        }
    };

    private Speech() {}

    static void start(Context c) {
        context = c.getApplicationContext();
    }

    /** The window is destroyed: no engine and no lock stays behind. */
    static void stop() {
        cancel();
        awake(false);
    }

    /** Is a text to speech engine installed? (The manifest's {@code queries} entry is what lets the phone answer this.) */
    @SuppressWarnings("deprecation")
    static boolean engine() {
        Context c = context;
        if (c == null) {
            return false;
        }
        try {
            return !c.getPackageManager().queryIntentServices(new Intent(TextToSpeech.Engine.INTENT_ACTION_TTS_SERVICE), 0).isEmpty();
        } catch (RuntimeException e) {
            Log.w(TAG, "could not look for a text to speech engine: " + e);
            return false;
        }
    }

    /** Start writing {@code text} into {@code path}, in {@code language} (then the phone's, then the engine's default). False: it could not start. */
    static boolean begin(final String text, final String language, final String path) {
        Context c = context;
        if (c == null || text == null || path == null) {
            return false;
        }
        synchronized (LOCK) {
            release();
            final int mine = ++run;
            state = SpeechRules.WORKING;
            try {
                // the engine answers later, on the main thread, and waits here for the lock until the field is set
                tts = new TextToSpeech(c, new TextToSpeech.OnInitListener() {
                    @Override
                    public void onInit(int status) {
                        ready(mine, status, text, language, path);
                    }
                });
            } catch (RuntimeException e) {
                Log.w(TAG, "could not start text to speech: " + e);
                state = SpeechRules.FAILED;
                return false;
            }
        }
        return true;
    }

    private static void ready(final int mine, int status, String text, String language, final String path) {
        synchronized (LOCK) {
            if (mine != run || tts == null) {
                return;
            }
            if (status != TextToSpeech.SUCCESS) {
                Log.w(TAG, "the text to speech engine did not start");
                finish(mine, SpeechRules.FAILED);
                return;
            }
            tts.setOnUtteranceProgressListener(new UtteranceProgressListener() {
                @Override
                public void onStart(String utteranceId) {}

                @Override
                public void onDone(String utteranceId) {
                    // the size only: never the text
                    Log.i(TAG, "text to speech: the message is written (" + new File(path).length() + " bytes)");
                    finish(mine, SpeechRules.READY);
                }

                @Override
                @SuppressWarnings("deprecation")
                public void onError(String utteranceId) {
                    finish(mine, SpeechRules.FAILED);
                }

                @Override
                public void onError(String utteranceId, int errorCode) {
                    finish(mine, SpeechRules.stateForError(errorCode));
                }

                @Override
                public void onStop(String utteranceId, boolean interrupted) {
                    finish(mine, SpeechRules.FAILED);
                }
            });
            String phone = Locale.getDefault().toLanguageTag();
            for (String tag : SpeechRules.candidates(language, phone)) {
                Locale locale = Locale.forLanguageTag(tag);
                if (SpeechRules.usable(tts.isLanguageAvailable(locale)) && SpeechRules.usable(tts.setLanguage(locale))) {
                    Log.i(TAG, "text to speech: speaking in " + tag);
                    break;
                }
            }
            int started;
            try {
                started = tts.synthesizeToFile(text, new Bundle(), new File(path), "sonostune-" + mine);
            } catch (RuntimeException e) {
                Log.w(TAG, "could not write the message: " + e);
                started = TextToSpeech.ERROR;
            }
            if (started != TextToSpeech.SUCCESS) {
                finish(mine, SpeechRules.FAILED);
            }
        }
    }

    /** The first answer of a run counts; a later one (a stop after the file is done) does not. */
    private static void finish(int mine, int result) {
        synchronized (LOCK) {
            if (mine == run && state == SpeechRules.WORKING) {
                state = result;
            }
        }
    }

    /** A {@link SpeechRules} number. */
    static int state() {
        return state;
    }

    /** Cut the engine off and let go of it. Safe when nothing runs. */
    static void cancel() {
        synchronized (LOCK) {
            run++;
            if (state == SpeechRules.WORKING) {
                state = SpeechRules.FAILED;
            }
            release();
        }
    }

    private static void release() {
        TextToSpeech e = tts;
        tts = null;
        if (e != null) {
            try {
                e.stop();
                e.shutdown();
            } catch (RuntimeException ex) {
                Log.w(TAG, "could not let go of text to speech: " + ex);
            }
        }
    }

    /** Hold ({@code true}) or let go ({@code false}) of a partial wake lock and a Wi-Fi lock. They also let go by themselves after a few minutes. */
    @SuppressWarnings("deprecation")
    static void awake(boolean on) {
        synchronized (LOCK) {
            HANDLER.removeCallbacks(LET_GO);
            if (!on) {
                if (wake != null && wake.isHeld()) {
                    wake.release();
                }
                if (wifi != null && wifi.isHeld()) {
                    wifi.release();
                }
                return;
            }
            Context c = context;
            if (c == null) {
                return;
            }
            try {
                if (wake == null) {
                    PowerManager power = (PowerManager) c.getSystemService(Context.POWER_SERVICE);
                    if (power != null) {
                        wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "sonostune:say");
                        wake.setReferenceCounted(false);
                    }
                }
                if (wifi == null) {
                    WifiManager manager = (WifiManager) c.getSystemService(Context.WIFI_SERVICE);
                    if (manager != null) {
                        wifi = manager.createWifiLock(Build.VERSION.SDK_INT >= 29 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF, "sonostune:say");
                        wifi.setReferenceCounted(false);
                    }
                }
                if (wake != null) {
                    wake.acquire(LOCKS_MAX_MS);
                }
                if (wifi != null) {
                    wifi.acquire();
                }
                HANDLER.postDelayed(LET_GO, LOCKS_MAX_MS);
            } catch (RuntimeException e) {
                // a phone that refuses the locks still plays the message: it only may not do so with the screen off
                Log.w(TAG, "could not keep the phone awake: " + e);
            }
        }
    }
}
