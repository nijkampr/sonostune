package nl.itsrene.tune;

import org.json.JSONArray;
import org.json.JSONObject;

import java.time.LocalDate;
import java.time.LocalTime;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.util.Arrays;

/**
 * The decisions about the clock rules' alarm, with no Android classes so a plain JVM test can run them (#88).
 * The Rust side says at which minutes of the day a rule starts or ends; this works out the next moment, and
 * whether the alarm may be exact. What a rule does is decided in Rust (src/app/clock.rs), not here.
 */
final class ClockSchedule {
    static final int DAY = 24 * 60;

    private ClockSchedule() {}

    /** The next alarm: when, which edge it is for, and whether Android may be asked for the exact minute. */
    static final class Plan {
        final long atMillis;
        final int minute;
        final boolean exact;

        Plan(long atMillis, int minute, boolean exact) {
            this.atMillis = atMillis;
            this.minute = minute;
            this.exact = exact;
        }
    }

    /**
     * The minutes of the day from {@code {"edges":[420,1260]}}, in order. An error answer, text that is not JSON,
     * and a number that is not a minute of the day give none: then no alarm is set, and nothing is guessed.
     */
    static int[] edges(String json) {
        if (json == null) {
            return new int[0];
        }
        try {
            JSONArray list = new JSONObject(json).optJSONArray("edges");
            if (list == null) {
                return new int[0];
            }
            int[] found = new int[list.length()];
            int n = 0;
            for (int i = 0; i < list.length(); i++) {
                int m = list.optInt(i, -1);
                if (m >= 0 && m < DAY) {
                    found[n++] = m;
                }
            }
            int[] out = Arrays.copyOf(found, n);
            Arrays.sort(out);
            return out;
        } catch (Exception e) {
            return new int[0];
        }
    }

    /** How long after now the alarm tries again while a profile is held past its end and the speaker could not be reached. */
    static final long RETRY_MS = 15 * 60 * 1000L;

    /** Whether Rust asks to try again soon: `{"retry":true}`. Anything else, an error answer included, is no. */
    static boolean retry(String json) {
        if (json == null) {
            return false;
        }
        try {
            return new JSONObject(json).optBoolean("retry", false);
        } catch (Exception e) {
            return false;
        }
    }

    /**
     * The next alarm: the next edge, or a retry in a quarter of an hour when Rust asks for one and that comes first.
     * A retry is never exact (it need not be) and is for "whatever time it is then" (minute -1).
     */
    static Plan nextOrRetry(int[] edges, boolean retry, ZonedDateTime now, boolean exact) {
        Plan edge = next(edges, now, exact);
        if (!retry) {
            return edge;
        }
        long again = now.toInstant().toEpochMilli() + RETRY_MS;
        return edge != null && edge.atMillis <= again ? edge : new Plan(again, -1, false);
    }

    /**
     * The first edge after {@code now}, today or tomorrow, in the zone of {@code now} (so a change of clock, summer
     * time included, is the zone's own). Null when there are no edges. {@code exact} is only passed on.
     */
    static Plan next(int[] edges, ZonedDateTime now, boolean exact) {
        ZoneId zone = now.getZone();
        LocalDate today = now.toLocalDate();
        Plan best = null;
        for (int minute : edges) {
            // a time that does not exist (the hour summer time skips) is moved on by the zone itself
            for (int day = 0; day <= 2; day++) {
                ZonedDateTime at = ZonedDateTime.of(today.plusDays(day), LocalTime.of(minute / 60, minute % 60), zone);
                if (at.isAfter(now)) {
                    long millis = at.toInstant().toEpochMilli();
                    if (best == null || millis < best.atMillis) {
                        best = new Plan(millis, minute, exact);
                    }
                    break;
                }
            }
        }
        return best;
    }

    /** Exact alarms need the "Alarms &amp; reminders" access from Android 12 (API 31) on; before that they are always allowed. */
    static boolean canUseExact(int sdk, boolean allowed) {
        return sdk < 31 || allowed;
    }

    /**
     * Which minute of the day to make the speaker match. An alarm that comes late is for the time it really is (a
     * rule that ended meanwhile must not be applied); one that comes a little early is for the minute it was set for.
     */
    static int minuteToApply(int scheduled, int nowMinute) {
        if (scheduled < 0 || scheduled >= DAY) {
            return nowMinute;
        }
        int late = ((nowMinute - scheduled) % DAY + DAY) % DAY;
        return late < DAY / 2 ? nowMinute : scheduled;
    }

    /** Ask for the exact-alarm access once, when there is a clock rule, it is not allowed, and the person was not asked before. */
    static boolean shouldAsk(boolean hasRules, boolean exactAllowed, boolean alreadyAsked, int sdk) {
        return sdk >= 31 && hasRules && !exactAllowed && !alreadyAsked;
    }
}
