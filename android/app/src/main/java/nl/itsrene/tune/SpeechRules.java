package nl.itsrene.tune;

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

    /** The voice has no such language at all. */
    static final int NO_LANGUAGE = 4;

    /** TextToSpeech.SUCCESS. */
    static final int INIT_SUCCESS = 0;

    /**
     * The language to ask for: the app's own, the one the person reads the app in. There is no fallback to the phone's language or the
     * engine's default: a message must not be read in another language's voice without anyone saying so. Null when the app has none.
     */
    static String language(String appTag) {
        return appTag == null || appTag.trim().isEmpty() ? null : appTag.trim();
    }

    /** What an init answer means: success goes on, anything else is a failure at once (it can arrive before the constructor returns). */
    static int stateForInit(int status) {
        return status == INIT_SUCCESS ? WORKING : FAILED;
    }

    /**
     * What to say when the language could not be set. {@code answers} are what {@code isLanguageAvailable} and {@code setLanguage}
     * said: -1 (LANG_MISSING_DATA) anywhere means the data is missing (install it), otherwise the voice does not speak the language.
     */
    static int stateForNoLanguage(int... answers) {
        for (int a : answers) {
            if (a == -1) {
                return NO_DATA;
            }
        }
        return NO_LANGUAGE;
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
