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
    public void theNotificationsOwnButtonsAlwaysPlay() {
        assertTrue(PlayerRules.playKeyAllowed(true, true, -1, 0));
        assertTrue(PlayerRules.playKeyAllowed(true, true, 0, 100 * MINUTE));
    }

    @Test
    public void aPlayKeyFromAnywhereElseNeedsRecentUse() {
        long now = 100 * MINUTE;
        assertFalse("a Bluetooth connect with nobody having touched anything", PlayerRules.playKeyAllowed(false, true, -1, now));
        assertTrue("a button pressed a minute ago", PlayerRules.playKeyAllowed(false, true, now - MINUTE, now));
        assertTrue("right at the limit", PlayerRules.playKeyAllowed(false, true, now - PlayerRules.RECENT_USE_MS, now));
        assertFalse("just past it", PlayerRules.playKeyAllowed(false, true, now - PlayerRules.RECENT_USE_MS - 1, now));
        assertFalse("long ago", PlayerRules.playKeyAllowed(false, true, 0, now));
        assertFalse("a clock that went backwards is no use", PlayerRules.playKeyAllowed(false, true, now + 1, now));
        assertEquals(5 * MINUTE, PlayerRules.RECENT_USE_MS);
    }

    @Test
    public void aSpeakerOnlyAMediaKeyNamedCanBeReadButNeverStarted() {
        long now = 100 * MINUTE;
        assertFalse("even the system's own player, and a button a second ago", PlayerRules.playKeyAllowed(true, false, now - 1_000, now));
        assertFalse(PlayerRules.playKeyAllowed(false, false, now - 1_000, now));
        assertTrue("the same press once the app or a button named the speaker", PlayerRules.playKeyAllowed(false, true, now - 1_000, now));
    }

    @Test
    public void aMediaKeysSpeakerIsBelievedOnlyWhenTheServiceHasNone() {
        assertTrue("a button or the app always names the speaker", PlayerRules.takesSpeakerFromIntent(false, true));
        assertTrue(PlayerRules.takesSpeakerFromIntent(false, false));
        assertFalse("the person picked another speaker since: the old receiver must not bring it back", PlayerRules.takesSpeakerFromIntent(true, true));
        assertTrue("a fresh process knows nothing else", PlayerRules.takesSpeakerFromIntent(true, false));
    }

    @Test
    public void aSoonerAskIsNeverPushedFurtherAway() {
        assertTrue("nothing waiting", PlayerRules.replacesPending(-1, 15_000));
        assertFalse("2 s after a button is waiting; the 15 s ask after the answer must not replace it", PlayerRules.replacesPending(2_000, 15_000));
        assertTrue("a sooner one replaces a later one", PlayerRules.replacesPending(300_000, 2_000));
        assertFalse("the same time changes nothing", PlayerRules.replacesPending(2_000, 2_000));
    }

    @Test
    public void theNotificationQuestionIsAskedTwiceAtMostAndOnceARun() {
        assertTrue(PlayerRules.askForNotifications(false, 0, false));
        assertTrue("a not now is asked once more, later", PlayerRules.askForNotifications(false, 1, false));
        assertFalse("never a third time", PlayerRules.askForNotifications(false, 2, false));
        assertFalse("not twice in one run", PlayerRules.askForNotifications(false, 0, true));
        assertFalse("already allowed", PlayerRules.askForNotifications(true, 0, false));
    }

    @Test
    public void aVolumeKeyChecksAgainWhenTheLastReadIsOld() {
        long now = 100 * MINUTE;
        assertTrue("never read", PlayerRules.needsFreshRead(-1, now));
        assertFalse("read a second ago", PlayerRules.needsFreshRead(now - 1_000, now));
        assertFalse("right at the limit", PlayerRules.needsFreshRead(now - PlayerRules.FRESH_READ_MS, now));
        assertTrue("just past it", PlayerRules.needsFreshRead(now - PlayerRules.FRESH_READ_MS - 1, now));
        assertTrue("with the screen off the slow check is far older", PlayerRules.needsFreshRead(now - PlayerRules.SCREEN_OFF_MS, now));
        assertTrue("a clock that went backwards is no read", PlayerRules.needsFreshRead(now + 1, now));
        assertEquals(30_000, PlayerRules.FRESH_READ_MS);
    }

    @Test
    public void theLimitIsFifteenMinutes() {
        assertEquals(15 * MINUTE, PlayerRules.IDLE_LIMIT_MS);
    }

    @Test
    public void a_speaker_only_a_media_key_named_is_read_and_never_changed() {
        assertFalse(PlayerRules.mayAct(false));
        assertTrue(PlayerRules.mayAct(true));
    }

    @Test
    public void theLocalNetworkQuestionIsOnlyForAndroid17AndNewer() {
        assertEquals(37, PlayerRules.LOCAL_NETWORK_SDK);
        assertFalse(PlayerRules.needsLocalNetworkPermission(36));
        assertTrue(PlayerRules.needsLocalNetworkPermission(37));
        assertTrue(PlayerRules.needsLocalNetworkPermission(40));
        assertFalse("an older phone is never asked", PlayerRules.askForLocalNetwork(36, false, false));
        assertTrue(PlayerRules.askForLocalNetwork(37, false, false));
    }

    @Test
    public void theLocalNetworkQuestionIsAskedUntilAllowedButNotTwiceInARun() {
        assertFalse("allowed", PlayerRules.askForLocalNetwork(37, true, false));
        assertFalse("asked in this run", PlayerRules.askForLocalNetwork(37, false, true));
    }
}
