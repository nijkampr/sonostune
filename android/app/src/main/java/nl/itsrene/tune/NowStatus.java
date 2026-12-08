package nl.itsrene.tune;

import org.json.JSONObject;

/**
 * What the notification shows, made from one line of the library's JSON (the answer of `now --json`, of
 * `pause --json`, or an error). No Android classes in here, so a plain JVM test can run it.
 */
final class NowStatus {
    /** The words for a state the library gave none for. {@code App} sets them from strings.xml when the process starts. */
    static volatile NowTexts texts = NowTexts.ENGLISH;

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
    /** The speaker's own word for what it is doing ("playing", "paused", "stopped", "starting"), or "" when the answer has none. */
    final String state;
    /** The track's name, or "" when the speaker gave none (the media notification shows the room then). */
    final String track;
    /** The artist, or "". */
    final String artist;
    /** Whether the speaker says there is a next track, and a track before. */
    final boolean canNext;
    final boolean canPrevious;

    NowStatus(String room, String title, String text, boolean canPause, boolean failed) {
        this(room, title, text, canPause, failed, "", "", "", false, false);
    }

    NowStatus(String room, String title, String text, boolean canPause, boolean failed, String state, String track, String artist, boolean canNext, boolean canPrevious) {
        this.room = room;
        this.title = title;
        this.text = text;
        this.canPause = canPause;
        this.failed = failed;
        this.state = state;
        this.track = track;
        this.artist = artist;
        this.canNext = canNext;
        this.canPrevious = canPrevious;
    }

    /** Is the speaker playing right now? */
    boolean playing() {
        return !failed && "playing".equals(state);
    }

    /** No speaker address yet, so there is nothing to ask. */
    static NowStatus noAddress() {
        return new NowStatus("", texts.noAddressTitle, texts.noAddressText, false, true);
    }

    /** Android keeps the app off the home network until the person allows it (Android 17 and newer), so nothing can be asked. */
    static NowStatus noLocalNetwork() {
        return new NowStatus("", texts.noNetworkTitle, texts.noNetworkText, false, true);
    }

    static NowStatus fromJson(String json) {
        if (json == null) {
            return unreadable();
        }
        try {
            JSONObject o = new JSONObject(json);
            JSONObject error = o.optJSONObject("error");
            if (error != null) {
                return new NowStatus("", text(error, "message", texts.errorFallback), text(error, "what_to_do", texts.errorTodoFallback), false, true);
            }
            if (o.optBoolean("ok", false)) {
                return new NowStatus("", text(o, "message", texts.done), "", false, false);
            }
            String room = text(o, "room", "");
            String state = text(o, "state", "");
            String track = text(o, "title", "");
            String artist = text(o, "artist", "");
            String title = track.isEmpty() ? (room.isEmpty() ? texts.nothing : room) : track;
            String second = artist.isEmpty() ? state : (state.isEmpty() ? artist : artist + ", " + state);
            JSONObject controls = o.optJSONObject("controls");
            boolean canPause = controls != null && controls.optBoolean("pause", false);
            boolean canNext = controls != null && controls.optBoolean("next", false);
            boolean canPrevious = controls != null && controls.optBoolean("previous", false);
            return new NowStatus(room, title, second, canPause, false, state, track, artist, canNext, canPrevious);
        } catch (org.json.JSONException e) {
            return unreadable();
        }
    }

    /** The answer could not be read, or the call failed unexpectedly. */
    static NowStatus unreadable() {
        return new NowStatus("", texts.unreadableTitle, texts.unreadableText, false, true);
    }

    /** The speaker did not answer in time. */
    static NowStatus timedOut() {
        return new NowStatus("", texts.timedOutTitle, texts.timedOutText, false, true);
    }

    /** Before the first answer. */
    static NowStatus asking() {
        return new NowStatus("", texts.appName, texts.asking, false, false);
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
