package nl.itsrene.tune;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class MotionRulesTest {
    @Test
    public void animationsAreOffWhenTheScaleIsZero() {
        assertFalse(MotionRules.animationsAllowed(0f));
    }

    @Test
    public void animationsAreOnForTheUsualScales() {
        assertTrue(MotionRules.animationsAllowed(1f));
        assertTrue(MotionRules.animationsAllowed(0.5f));
        assertTrue(MotionRules.animationsAllowed(10f));
    }

    @Test
    public void aScaleThatMakesNoSenseIsTakenAsOff() {
        assertFalse(MotionRules.animationsAllowed(-1f));
        assertFalse(MotionRules.animationsAllowed(Float.NaN));
        assertFalse(MotionRules.animationsAllowed(Float.POSITIVE_INFINITY));
    }

    @Test
    public void theFirstTickIsAlwaysDue() {
        assertTrue(MotionRules.tickDue(-1, 0));
        assertTrue(MotionRules.tickDue(-1, 5));
    }

    @Test
    public void aSecondTickTooSoonIsNotGiven() {
        assertFalse(MotionRules.tickDue(1000, 1000));
        assertFalse(MotionRules.tickDue(1000, 1000 + MotionRules.TICK_GAP_MS - 1));
    }

    @Test
    public void aTickAfterTheGapIsGiven() {
        assertTrue(MotionRules.tickDue(1000, 1000 + MotionRules.TICK_GAP_MS));
        assertTrue(MotionRules.tickDue(1000, 9000));
    }

    @Test
    public void aClockThatWentBackDoesNotBlockTicksForever() {
        assertTrue(MotionRules.tickDue(5000, 100));
    }
}
