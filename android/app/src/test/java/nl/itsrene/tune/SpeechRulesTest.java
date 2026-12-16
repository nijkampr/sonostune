package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.util.Arrays;
import org.junit.Test;

public class SpeechRulesTest {
    @Test
    public void theAppsLanguageComesBeforeThePhones() {
        assertEquals(Arrays.asList("nl", "en-US"), SpeechRules.candidates("nl", "en-US"));
    }

    @Test
    public void aTagIsTriedOnceWhateverItsCase() {
        assertEquals(Arrays.asList("en"), SpeechRules.candidates("en", "EN"));
    }

    @Test
    public void aMissingTagIsLeftOutAndNothingLeftMeansTheEnginesOwnDefault() {
        assertEquals(Arrays.asList("nl-NL"), SpeechRules.candidates(null, " nl-NL "));
        assertEquals(Arrays.asList("en"), SpeechRules.candidates("", "en"));
        assertTrue(SpeechRules.candidates(null, "").isEmpty());
    }

    @Test
    public void onlyAnAvailableLanguageIsUsed() {
        // TextToSpeech: LANG_COUNTRY_VAR_AVAILABLE 2, LANG_COUNTRY_AVAILABLE 1, LANG_AVAILABLE 0, LANG_MISSING_DATA -1, LANG_NOT_SUPPORTED -2
        assertTrue(SpeechRules.usable(2));
        assertTrue(SpeechRules.usable(1));
        assertTrue(SpeechRules.usable(0));
        assertFalse(SpeechRules.usable(-1));
        assertFalse(SpeechRules.usable(-2));
    }

    @Test
    public void missingVoiceDataIsToldApartFromAFailure() {
        assertEquals(SpeechRules.NO_DATA, SpeechRules.stateForError(-9));
        assertEquals(SpeechRules.FAILED, SpeechRules.stateForError(-3));
        assertEquals(SpeechRules.FAILED, SpeechRules.stateForError(-1));
    }

    @Test
    public void theNumbersAreTheOnesTheRustSideReads() {
        assertEquals(0, SpeechRules.WORKING);
        assertEquals(1, SpeechRules.READY);
        assertEquals(2, SpeechRules.NO_DATA);
        assertEquals(3, SpeechRules.FAILED);
    }
}
