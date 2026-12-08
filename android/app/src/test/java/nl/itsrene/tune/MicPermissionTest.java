package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class MicPermissionTest {
    @Test
    public void grantedBeatsEverythingElse() {
        assertEquals(MicPermission.GRANTED, MicPermission.state(true, 0, false));
        assertEquals(MicPermission.GRANTED, MicPermission.state(true, 2, true));
    }

    @Test
    public void theFirstTimeItIsNotAsked() {
        assertEquals(MicPermission.NOT_ASKED, MicPermission.state(false, 0, false));
        assertTrue(MicPermission.mayAsk(MicPermission.NOT_ASKED));
    }

    @Test
    public void oneNoMayBeAskedAboutOnceMore() {
        assertEquals(MicPermission.DENIED_ONCE, MicPermission.state(false, 1, false));
        assertTrue(MicPermission.mayAsk(MicPermission.DENIED_ONCE));
    }

    @Test
    public void twoNosMeanTheSettingsAndNoMoreQuestions() {
        assertEquals(MicPermission.BLOCKED, MicPermission.state(false, 2, false));
        assertEquals(MicPermission.BLOCKED, MicPermission.state(false, 5, false));
        assertFalse(MicPermission.mayAsk(MicPermission.BLOCKED));
    }

    @Test
    public void whileTheQuestionIsOnTheScreenItIsNotAskedAgain() {
        assertEquals(MicPermission.ASKING, MicPermission.state(false, 0, true));
        assertEquals(MicPermission.ASKING, MicPermission.state(false, 1, true));
        assertFalse(MicPermission.mayAsk(MicPermission.ASKING));
        assertFalse(MicPermission.mayAsk(MicPermission.GRANTED));
    }

    @Test
    public void aNoCountsOneAndNeverGoesPastTheLimit() {
        assertEquals(1, MicPermission.afterAnswer(0, false, true));
        assertEquals(2, MicPermission.afterAnswer(1, false, true));
        assertEquals(2, MicPermission.afterAnswer(2, false, true));
    }

    @Test
    public void aNoWithDontAskAgainEndsTheAskingAtOnce() {
        assertEquals(MicPermission.MAX_NOS, MicPermission.afterAnswer(0, false, false));
        assertEquals(MicPermission.BLOCKED, MicPermission.state(false, MicPermission.afterAnswer(0, false, false), false));
    }

    @Test
    public void aYesStartsTheCountAgain() {
        assertEquals(0, MicPermission.afterAnswer(1, true, true));
        // taken back in the settings later: asked afresh, as the first time
        assertEquals(MicPermission.NOT_ASKED, MicPermission.state(false, 0, false));
    }

    @Test
    public void anEmptyAnswerIsNotANo() {
        assertFalse(MicPermission.isAnswer(0));
        assertTrue(MicPermission.isAnswer(1));
    }

    @Test
    public void theNumbersAreTheOnesTheRustSideReads() {
        assertEquals(0, MicPermission.GRANTED);
        assertEquals(1, MicPermission.NOT_ASKED);
        assertEquals(2, MicPermission.DENIED_ONCE);
        assertEquals(3, MicPermission.BLOCKED);
        assertEquals(4, MicPermission.ASKING);
    }
}
