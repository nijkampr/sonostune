package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class SpeechRulesTest {
    @Test
    public void onlyTheAppsLanguageIsAsked() {
        assertEquals("nl", SpeechRules.language("nl"));
        assertEquals("nl", SpeechRules.language(" nl "));
        assertNull(SpeechRules.language(null));
        assertNull(SpeechRules.language(" "));
    }

    @Test
    public void anInitAnswerThatIsNotSuccessFailsAtOnce() {
        assertEquals(SpeechRules.WORKING, SpeechRules.stateForInit(0));
        assertEquals(SpeechRules.FAILED, SpeechRules.stateForInit(-1));
        assertEquals(SpeechRules.FAILED, SpeechRules.stateForInit(1));
    }

    @Test
    public void missingDataIsToldApartFromALanguageTheVoiceDoesNotSpeak() {
        assertEquals(SpeechRules.NO_DATA, SpeechRules.stateForNoLanguage(-1));
        assertEquals(SpeechRules.NO_DATA, SpeechRules.stateForNoLanguage(0, -1));
        assertEquals(SpeechRules.NO_LANGUAGE, SpeechRules.stateForNoLanguage(-2));
        assertEquals(SpeechRules.NO_LANGUAGE, SpeechRules.stateForNoLanguage(-2, -2));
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
        assertEquals(4, SpeechRules.NO_LANGUAGE);
    }
}
