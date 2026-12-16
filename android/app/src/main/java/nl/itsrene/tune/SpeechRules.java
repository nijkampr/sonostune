package nl.itsrene.tune;

import java.util.ArrayList;
import java.util.List;

/**
 * The choices of {@link Speech} that need no Android classes, so a plain JVM tests them. The state numbers are the ones the Rust side
 * reads (src/app/phone_voice.rs, {@code Progress::from_code}).
 */
final class SpeechRules {
    static final int WORKING = 0;
    static final int READY = 1;
    /** The engine has no voice data for the language, or it is not installed yet. */
    static final int NO_DATA = 2;
    static final int FAILED = 3;

    /** TextToSpeech.ERROR_NOT_INSTALLED_YET: the voice data is missing. */
    static final int ERROR_NOT_INSTALLED_YET = -9;

    private SpeechRules() {}

    /**
     * The languages to try, best first: the app's own (the one the person sees), then the phone's. A tag is tried once, whatever its case.
     * When none is available the engine keeps its own default voice.
     */
    static List<String> candidates(String appTag, String phoneTag) {
        List<String> out = new ArrayList<>();
        for (String tag : new String[] {appTag, phoneTag}) {
            if (tag == null || tag.trim().isEmpty()) {
                continue;
            }
            boolean seen = false;
            for (String other : out) {
                seen |= other.equalsIgnoreCase(tag.trim());
            }
            if (!seen) {
                out.add(tag.trim());
            }
        }
        return out;
    }

    /** What {@code TextToSpeech.isLanguageAvailable} and {@code setLanguage} answer: 0 or more is a language the engine can speak. */
    static boolean usable(int availability) {
        return availability >= 0;
    }

    /** The state for an error code an utterance ended with. */
    static int stateForError(int errorCode) {
        return errorCode == ERROR_NOT_INSTALLED_YET ? NO_DATA : FAILED;
    }
}
