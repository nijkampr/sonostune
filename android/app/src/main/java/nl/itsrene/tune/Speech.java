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
 * (which also lets go of the engine after a good run). {@link #awake} holds a wake lock and a Wi-Fi lock while the speaker fetches
 * the file and the music is put back. From Android 14 the Wi-Fi lock only works with the screen on and the app in front (the
 * platform's documentation), so with the screen off only the wake lock helps, and that is not tried on a real phone.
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

    /**
     * The window is destroyed: cut a message off. This does not let go of the locks: Rust may still be putting the music back, and its
     * {@code Awake} guard calls {@link #awake}(false) when that is done. The timer ({@link #LOCKS_MAX_MS}) is the backstop. Any
     * {@code onDestroy} of the window ends its process anyway (after the put-back), so a message cannot outlive it.
     */
    static void stop() {
        cancel();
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

    /** One run: what to say and where it stands. The fields after the constructor are read and written under {@link #LOCK}. */
    private static final class Job {
        final int mine;
        final String text;
        final String language;
        final String path;
        /** The engine said it is ready, possibly before the constructor returned (then {@link #tts} is still null). */
        boolean inited;

        Job(int mine, String text, String language, String path) {
            this.mine = mine;
            this.text = text;
            this.language = language;
            this.path = path;
        }
    }

    /**
     * Start writing {@code text} into {@code path}, in {@code language} (the app's own, with no fallback to another). False: it could not
     * start. The engine is made outside the lock, because it may answer on this very thread before the constructor returns.
     */
    static boolean begin(String text, String language, String path) {
        Context c = context;
        if (c == null || text == null || path == null) {
            return false;
        }
        final Job job;
        TextToSpeech old;
        synchronized (LOCK) {
            old = detach();
            job = new Job(++run, text, language, path);
            state = SpeechRules.WORKING;
        }
        shutDown(old);
        TextToSpeech made;
        try {
            made = new TextToSpeech(c, new TextToSpeech.OnInitListener() {
                @Override
                public void onInit(int status) {
                    if (SpeechRules.stateForInit(status) != SpeechRules.WORKING) {
                        // also when it comes before the constructor returns and tts is still null: do not wait for the timeout
                        Log.w(TAG, "the text to speech engine did not start");
                        finish(job.mine, SpeechRules.FAILED);
                        return;
                    }
                    boolean go;
                    synchronized (LOCK) {
                        if (job.mine != run) {
                            return;
                        }
                        job.inited = true;
                        go = tts != null;
                    }
                    if (go) {
                        work(job);
                    }
                }
            });
        } catch (RuntimeException e) {
            Log.w(TAG, "could not start text to speech: " + e);
            finish(job.mine, SpeechRules.FAILED);
            return false;
        }
        boolean go = false;
        TextToSpeech drop = null;
        synchronized (LOCK) {
            if (job.mine != run) {
                drop = made;
            } else {
                tts = made;
                go = job.inited;
            }
        }
        shutDown(drop);
        if (go) {
            work(job);
        }
        return true;
    }

    /** The binder calls (language, writing the file) run on a thread of their own: not on the main thread and not under the lock. */
    private static void work(final Job job) {
        Thread t = new Thread(new Runnable() {
            @Override
            public void run() {
                try {
                    speak(job);
                } catch (RuntimeException e) {
                    Log.w(TAG, "could not write the message: " + e);
                    finish(job.mine, SpeechRules.FAILED);
                }
            }
        }, "sonostune-say");
        t.setDaemon(true);
        t.start();
    }

    private static void speak(final Job job) {
        final TextToSpeech e;
        synchronized (LOCK) {
            if (job.mine != run) {
                return;
            }
            e = tts;
        }
        if (e == null) {
            return;
        }
        e.setOnUtteranceProgressListener(new UtteranceProgressListener() {
            @Override
            public void onStart(String utteranceId) {}

            @Override
            public void onDone(String utteranceId) {
                // the size only: never the text
                Log.i(TAG, "text to speech: the message is written (" + new File(job.path).length() + " bytes)");
                finish(job.mine, SpeechRules.READY);
            }

            @Override
            @SuppressWarnings("deprecation")
            public void onError(String utteranceId) {
                finish(job.mine, SpeechRules.FAILED);
            }

            @Override
            public void onError(String utteranceId, int errorCode) {
                finish(job.mine, SpeechRules.stateForError(errorCode));
            }

            @Override
            public void onStop(String utteranceId, boolean interrupted) {
                finish(job.mine, SpeechRules.FAILED);
            }
        });
        String tag = SpeechRules.language(job.language);
        if (tag == null) {
            finish(job.mine, SpeechRules.NO_LANGUAGE);
            return;
        }
        Locale locale = Locale.forLanguageTag(tag);
        int available = e.isLanguageAvailable(locale);
        if (!SpeechRules.usable(available)) {
            finish(job.mine, SpeechRules.stateForNoLanguage(available));
            return;
        }
        int set = e.setLanguage(locale);
        if (!SpeechRules.usable(set)) {
            finish(job.mine, SpeechRules.stateForNoLanguage(available, set));
            return;
        }
        int started = e.synthesizeToFile(job.text, new Bundle(), new File(job.path), "sonostune-" + job.mine);
        if (started != TextToSpeech.SUCCESS) {
            finish(job.mine, SpeechRules.FAILED);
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
        TextToSpeech old;
        synchronized (LOCK) {
            run++;
            if (state == SpeechRules.WORKING) {
                state = SpeechRules.FAILED;
            }
            old = detach();
        }
        shutDown(old);
    }

    /** Take the engine out of the field (under the lock); the caller shuts it down outside the lock, because that is a binder call. */
    private static TextToSpeech detach() {
        TextToSpeech e = tts;
        tts = null;
        return e;
    }

    private static void shutDown(TextToSpeech e) {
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
                        wifi = manager.createWifiLock(Build.VERSION.SDK_INT >= 34 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF, "sonostune:say");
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
