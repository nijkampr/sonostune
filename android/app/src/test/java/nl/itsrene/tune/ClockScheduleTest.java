package nl.itsrene.tune;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.time.ZoneId;
import java.time.ZonedDateTime;

public class ClockScheduleTest {
    private static final ZoneId AMSTERDAM = ZoneId.of("Europe/Amsterdam");

    private static ZonedDateTime at(String iso) {
        return ZonedDateTime.parse(iso + "[Europe/Amsterdam]");
    }

    private static long millis(String iso) {
        return at(iso).toInstant().toEpochMilli();
    }

    @Test
    public void theNextEdgeToday() {
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {420, 1260}, at("2026-12-08T20:00:00+01:00"), true);
        assertEquals(1260, plan.minute);
        assertEquals(millis("2026-12-08T21:00:00+01:00"), plan.atMillis);
    }

    @Test
    public void afterTheLastEdgeItIsTomorrowsFirst() {
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {420, 1260}, at("2026-12-08T21:00:00.2+01:00"), true);
        assertEquals(420, plan.minute);
        assertEquals(millis("2026-12-09T07:00:00+01:00"), plan.atMillis);
    }

    @Test
    public void anEdgeThatIsThisVeryMomentIsNotTheNextOne() {
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {1260}, at("2026-12-08T21:00:00+01:00"), true);
        assertEquals(millis("2026-12-09T21:00:00+01:00"), plan.atMillis);
    }

    @Test
    public void justBeforeMidnightTheNextEdgeIsAfterIt() {
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {10, 1380}, at("2026-12-08T23:50:00+01:00"), true);
        assertEquals(10, plan.minute);
        assertEquals(millis("2026-12-09T00:10:00+01:00"), plan.atMillis);
    }

    @Test
    public void noEdgesNoAlarm() {
        assertNull(ClockSchedule.next(new int[0], at("2026-12-08T12:00:00+01:00"), true));
    }

    @Test
    public void exactOrNotIsPassedOn() {
        assertTrue(ClockSchedule.next(new int[] {600}, at("2026-12-08T08:00:00+01:00"), true).exact);
        assertFalse(ClockSchedule.next(new int[] {600}, at("2026-12-08T08:00:00+01:00"), false).exact);
    }

    @Test
    public void theHourSummerTimeSkipsMovesTheAlarmOn() {
        // 2026-03-29: at 02:00 the clock goes to 03:00, so 02:30 does not exist
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {150}, at("2026-03-29T01:00:00+01:00"), true);
        assertNotNull(plan);
        assertEquals(millis("2026-03-29T03:30:00+02:00"), plan.atMillis);
        // and the day after is the normal 02:30
        plan = ClockSchedule.next(new int[] {150}, at("2026-03-29T04:00:00+02:00"), true);
        assertEquals(millis("2026-03-30T02:30:00+02:00"), plan.atMillis);
    }

    @Test
    public void theHourThatComesTwiceIsSetOnce() {
        // 2026-10-25: at 03:00 the clock goes back to 02:00, so 02:30 comes twice
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {150}, at("2026-10-25T01:00:00+02:00"), true);
        assertEquals(millis("2026-10-25T02:30:00+02:00"), plan.atMillis);
        // after the first one has gone off, the next is tomorrow's: the second 02:30 is not a new start
        plan = ClockSchedule.next(new int[] {150}, ZonedDateTime.parse("2026-10-25T02:30:00.3+02:00").withZoneSameInstant(AMSTERDAM), true);
        assertEquals(millis("2026-10-26T02:30:00+01:00"), plan.atMillis);
    }

    @Test
    public void aNewTimeZoneGivesTheLocalTimeThere() {
        ZonedDateTime london = ZonedDateTime.parse("2026-12-08T20:00:00Z[Europe/London]");
        ClockSchedule.Plan plan = ClockSchedule.next(new int[] {1260}, london, true);
        assertEquals(ZonedDateTime.parse("2026-12-08T21:00:00Z[Europe/London]").toInstant().toEpochMilli(), plan.atMillis);
    }

    @Test
    public void exactAlarmsAreAlwaysAllowedBeforeAndroid12AndOtherwiseNeedTheAccess() {
        assertTrue(ClockSchedule.canUseExact(30, false));
        assertTrue(ClockSchedule.canUseExact(26, false));
        assertFalse(ClockSchedule.canUseExact(31, false));
        assertFalse(ClockSchedule.canUseExact(36, false));
        assertTrue(ClockSchedule.canUseExact(34, true));
    }

    @Test
    public void edgesAreReadInOrderAndOnlyMinutesOfTheDayCount() {
        assertArrayEquals(new int[] {420, 1260}, ClockSchedule.edges("{\"version\":1,\"edges\":[1260,420]}"));
        assertArrayEquals(new int[0], ClockSchedule.edges("{\"version\":1,\"edges\":[]}"));
        assertArrayEquals(new int[] {0, 1439}, ClockSchedule.edges("{\"edges\":[1440,0,-1,1439,\"x\"]}"));
    }

    @Test
    public void anErrorAnswerOrGarbageSetsNoAlarm() {
        assertArrayEquals(new int[0], ClockSchedule.edges("{\"version\":1,\"error\":{\"message\":\"no\"}}"));
        assertArrayEquals(new int[0], ClockSchedule.edges("not json"));
        assertArrayEquals(new int[0], ClockSchedule.edges(""));
        assertArrayEquals(new int[0], ClockSchedule.edges(null));
    }

    @Test
    public void anAlarmThatComesLateIsForTheTimeItReallyIs() {
        // set for 21:00, came at 21:40: the rules at 21:40 count (a rule that ended at 21:30 must not be applied)
        assertEquals(21 * 60 + 40, ClockSchedule.minuteToApply(21 * 60, 21 * 60 + 40));
        // an hour late across midnight
        assertEquals(30, ClockSchedule.minuteToApply(23 * 60 + 30, 30));
        // exactly on time
        assertEquals(1260, ClockSchedule.minuteToApply(1260, 1260));
    }

    @Test
    public void anAlarmThatComesEarlyIsForTheMinuteItWasSetFor() {
        // 20:59 for an alarm set for 21:00: the rule that starts at 21:00 must not be missed
        assertEquals(1260, ClockSchedule.minuteToApply(1260, 1259));
        // 23:59 for an alarm set for 00:00
        assertEquals(0, ClockSchedule.minuteToApply(0, 1439));
    }

    @Test
    public void aMinuteThatIsNoMinuteMeansNow() {
        assertEquals(500, ClockSchedule.minuteToApply(-1, 500));
        assertEquals(500, ClockSchedule.minuteToApply(1440, 500));
    }

    @Test
    public void aRetryIsAskedForOnlyByTheAnswer() {
        assertTrue(ClockSchedule.retry("{\"version\":1,\"edges\":[],\"retry\":true}"));
        assertFalse(ClockSchedule.retry("{\"edges\":[420],\"retry\":false}"));
        assertFalse(ClockSchedule.retry("{\"edges\":[420]}"));
        assertFalse(ClockSchedule.retry("{\"error\":{\"message\":\"no\"}}"));
        assertFalse(ClockSchedule.retry("not json"));
        assertFalse(ClockSchedule.retry(null));
    }

    @Test
    public void aRetryComesInAQuarterOfAnHourUnlessTheNextEdgeIsSooner() {
        ZonedDateTime now = at("2026-12-08T23:10:00+01:00");
        long soon = now.toInstant().toEpochMilli() + ClockSchedule.RETRY_MS;
        ClockSchedule.Plan retry = ClockSchedule.nextOrRetry(new int[] {420}, true, now, true);
        assertEquals(soon, retry.atMillis);
        assertEquals(-1, retry.minute);
        assertFalse("a retry need not be exact", retry.exact);
        // an edge in five minutes comes first
        ClockSchedule.Plan edge = ClockSchedule.nextOrRetry(new int[] {23 * 60 + 15}, true, now, true);
        assertEquals(23 * 60 + 15, edge.minute);
        // no edges at all, but a retry asked for
        assertEquals(soon, ClockSchedule.nextOrRetry(new int[0], true, now, true).atMillis);
        // no retry asked for: the same as the next edge
        assertEquals(420, ClockSchedule.nextOrRetry(new int[] {420}, false, now, true).minute);
        assertNull(ClockSchedule.nextOrRetry(new int[0], false, now, true));
    }

    @Test
    public void theAccessIsAskedForOnceAndOnlyWhenItIsNeeded() {
        assertTrue(ClockSchedule.shouldAsk(true, false, false, 34));
        assertFalse("no clock rule yet", ClockSchedule.shouldAsk(false, false, false, 34));
        assertFalse("already allowed", ClockSchedule.shouldAsk(true, true, false, 34));
        assertFalse("asked before", ClockSchedule.shouldAsk(true, false, true, 34));
        assertFalse("nothing to ask before Android 12", ClockSchedule.shouldAsk(true, false, false, 30));
    }
}
