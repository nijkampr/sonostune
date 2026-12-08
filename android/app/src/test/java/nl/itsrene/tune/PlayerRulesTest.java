package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class PlayerRulesTest {
    private static final long MINUTE = 60_000;

    @Test
    public void theScreenOffAsksRarely() {
        assertEquals(PlayerRules.PLAYING_MS, PlayerRules.delayMs(true, true));
        assertEquals(PlayerRules.QUIET_MS, PlayerRules.delayMs(true, false));
        assertEquals(PlayerRules.SCREEN_OFF_MS, PlayerRules.delayMs(false, true));
        assertEquals(PlayerRules.SCREEN_OFF_MS, PlayerRules.delayMs(false, false));
        assertTrue("with the screen off it is far slower than with it on", PlayerRules.SCREEN_OFF_MS >= 10 * PlayerRules.PLAYING_MS);
        assertTrue(PlayerRules.PLAYING_MS >= 10_000);
    }

    @Test
    public void playingNeverGoesAway() {
        PlayerRules rules = new PlayerRules();
        for (long t = 0; t < 5 * 60 * MINUTE; t += MINUTE) {
            assertFalse(rules.idleTooLong(true, t));
        }
    }

    @Test
    public void quietForTheWholeLimitGoesAwayAndNotBefore() {
        PlayerRules rules = new PlayerRules();
        assertFalse(rules.idleTooLong(false, 100 * MINUTE));
        assertFalse(rules.idleTooLong(false, 100 * MINUTE + PlayerRules.IDLE_LIMIT_MS - 1));
        assertTrue(rules.idleTooLong(false, 100 * MINUTE + PlayerRules.IDLE_LIMIT_MS));
    }

    @Test
    public void playingAgainStartsTheCountOver() {
        PlayerRules rules = new PlayerRules();
        assertFalse(rules.idleTooLong(false, 0));
        assertFalse(rules.idleTooLong(false, 14 * MINUTE));
        assertFalse(rules.idleTooLong(true, 14 * MINUTE + 1));
        assertFalse("the quiet time before it played does not count", rules.idleTooLong(false, 20 * MINUTE));
        assertFalse(rules.idleTooLong(false, 20 * MINUTE + PlayerRules.IDLE_LIMIT_MS - 1));
        assertTrue(rules.idleTooLong(false, 20 * MINUTE + PlayerRules.IDLE_LIMIT_MS));
    }

    @Test
    public void theLimitIsFifteenMinutes() {
        assertEquals(15 * MINUTE, PlayerRules.IDLE_LIMIT_MS);
    }
}
