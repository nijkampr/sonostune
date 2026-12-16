package nl.itsrene.tune;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class EditorActionsTest {
    @Test
    public void theFirstActionIsAPress() {
        assertTrue(new EditorActions().takes(0));
    }

    @Test
    public void theUpOfTheSamePressIsHeldBack() {
        EditorActions actions = new EditorActions();
        assertTrue(actions.takes(1000));
        assertFalse(actions.takes(1017));
    }

    @Test
    public void aSecondPressLaterOnIsAPressAgain() {
        EditorActions actions = new EditorActions();
        assertTrue(actions.takes(1000));
        assertFalse(actions.takes(1017));
        assertTrue(actions.takes(1000 + EditorActions.SAME_PRESS_MS));
        assertFalse(actions.takes(1000 + EditorActions.SAME_PRESS_MS + 17));
    }

    @Test
    public void justUnderTheLimitIsStillTheSamePress() {
        EditorActions actions = new EditorActions();
        assertTrue(actions.takes(5000));
        assertFalse(actions.takes(5000 + EditorActions.SAME_PRESS_MS - 1));
    }

    @Test
    public void aClockThatStartsAtZeroWorks() {
        EditorActions actions = new EditorActions();
        assertTrue(actions.takes(0));
        assertFalse(actions.takes(10));
    }
}
