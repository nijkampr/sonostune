package nl.itsrene.tune;

import org.json.JSONObject;

/**
 * What the notification shows, made from one line of the library's JSON (the answer of `now --json`, of
 * `pause --json`, or an error). No Android classes in here, so a plain JVM test can run it.
 */
final class NowStatus {
    /** The room's name, or "" when the answer has none. */
    final String room;
    /** The first line: the track, or the room when the speaker gave no track. */
    final String title;
    /** The second line: the artist and the state, or what to do after a problem. */
    final String text;
    /** Whether the speaker says it can be paused right now. */
    final boolean canPause;
    /** The answer was an error, or could not be read. */
    final boolean failed;

    NowStatus(String room, String title, String text, boolean canPause, boolean failed) {
        this.room = room;
        this.title = title;
        this.text = text;
        this.canPause = canPause;
        this.failed = failed;
    }

    /** No speaker address yet, so there is nothing to ask. */
    static NowStatus noAddress() {
        return new NowStatus("", "No speaker yet", "Open sonostune with the speaker's address to start.", false, true);
    }

    static NowStatus fromJson(String json) {
        if (json == null) {
            return unreadable();
        }
        try {
            JSONObject o = new JSONObject(json);
            JSONObject error = o.optJSONObject("error");
            if (error != null) {
                return new NowStatus("", text(error, "message", "Something went wrong."), text(error, "what_to_do", "Try again."), false, true);
            }
            if (o.optBoolean("ok", false)) {
                return new NowStatus("", text(o, "message", "Done."), "", false, false);
            }
            String room = text(o, "room", "");
            String state = text(o, "state", "");
            String track = text(o, "title", "");
            String artist = text(o, "artist", "");
            String title = track.isEmpty() ? (room.isEmpty() ? "Nothing to show" : room) : track;
            String second = artist.isEmpty() ? state : (state.isEmpty() ? artist : artist + ", " + state);
            JSONObject controls = o.optJSONObject("controls");
            boolean canPause = controls != null && controls.optBoolean("pause", false);
            return new NowStatus(room, title, second, canPause, false);
        } catch (org.json.JSONException e) {
            return unreadable();
        }
    }

    /** The answer could not be read, or the call failed unexpectedly. */
    static NowStatus unreadable() {
        return new NowStatus("", "Couldn't read the speaker's answer", "Press Refresh. If it keeps happening, update sonostune.", false, true);
    }

    /** A string field, or the fallback when it is missing or null (the JSON says "nothing" as null). */
    private static String text(JSONObject o, String key, String fallback) {
        if (o.isNull(key)) {
            return fallback;
        }
        String value = o.optString(key, fallback).trim();
        return value.isEmpty() ? fallback : value;
    }
}
