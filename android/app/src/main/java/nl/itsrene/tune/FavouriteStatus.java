package nl.itsrene.tune;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * What the home screen widget and the quick settings tile show for the favourite room, made from the library's JSON
 * (the answers of `now --json`, `status --json` and a change). Every word on screen that is not a fixed label comes
 * from the library. No Android classes in here, so a plain JVM test can run it.
 */
final class FavouriteStatus {
    static final int TILE_UNAVAILABLE = 0;
    static final int TILE_INACTIVE = 1;
    static final int TILE_ACTIVE = 2;

    /** The room's name, or "" when the answer has none. */
    final String room;
    /** The first line: the track, or the room when the speaker gave no track. */
    final String title;
    /** The second line: the artist and the state, or what the last tap did, or what to do after a problem. */
    final String text;
    /** The state could not be read: no room, no answer, or an answer that is not ours. */
    final boolean failed;
    /** The room is playing right now. */
    final boolean playing;
    /** The play and pause button makes sense: the source has one (the TV input and a line in have none). */
    final boolean showToggle;
    /** The room plays the TV, so night sound and speech enhancement are shown. */
    final boolean showSound;
    final boolean night;
    final boolean speech;
    /**
     * The state could not be read and only the app can fix it: no room was ever picked, or another speaker answers at the kept
     * address (the library's error code {@code no_speaker}). Any other failure (the speaker does not answer, UPnP is off) is
     * worth another try, so a tap reads again.
     */
    final boolean opensApp;

    FavouriteStatus(String room, String title, String text, boolean failed, boolean playing, boolean showToggle, boolean showSound, boolean night, boolean speech, boolean opensApp) {
        this.room = room;
        this.title = title;
        this.text = text;
        this.failed = failed;
        this.playing = playing;
        this.showToggle = showToggle;
        this.showSound = showSound;
        this.night = night;
        this.speech = speech;
        this.opensApp = opensApp;
    }

    /** The answer could not be read, or the call failed unexpectedly. */
    static FavouriteStatus unreadable() {
        return problem(NowStatus.unreadable(), null);
    }

    /** The speaker did not answer in time: a tap reads again. */
    static FavouriteStatus timedOut() {
        return problem(NowStatus.timedOut(), null);
    }

    /** The home network is not allowed (Android 17 and newer): only the app can fix it, so a tap opens it. */
    static FavouriteStatus noLocalNetwork() {
        NowStatus n = NowStatus.noLocalNetwork();
        return new FavouriteStatus("", n.title, n.text, true, false, false, false, false, false, true);
    }

    /** A failure: the error's own words, and whether only the app can fix it (the error code is {@code no_speaker}). */
    private static FavouriteStatus problem(NowStatus n, JSONObject json) {
        JSONObject error = json == null ? null : json.optJSONObject("error");
        boolean opensApp = error != null && "no_speaker".equals(error.optString("code", ""));
        return new FavouriteStatus("", n.title, n.text, true, false, false, false, false, false, opensApp);
    }

    /** Whether the answer of `now` says the room plays the TV, which is when the switches are read too (`status`). */
    static boolean wantsSound(String nowJson) {
        JSONObject o = parse(nowJson);
        return o != null && o.optJSONObject("error") == null && "tv".equals(o.optString("source", ""));
    }

    /** The state from the answer of `now`, and of `status` when it was asked (null when not, or when it failed). */
    static FavouriteStatus from(String nowJson, String statusJson) {
        NowStatus now = NowStatus.fromJson(nowJson);
        JSONObject o = parse(nowJson);
        if (now.failed || o == null) {
            return now.failed ? problem(now, o) : unreadable();
        }
        String source = o.optString("source", "");
        boolean playing = "playing".equals(o.optString("state", ""));
        // a source with a play and pause button: music from a queue, Spotify, radio, a file or a web address
        boolean music = "queue".equals(source) || "spotify".equals(source) || "radio".equals(source) || "file".equals(source) || "stream".equals(source);
        boolean showToggle = now.canPause || (!playing && music);
        JSONObject st = "tv".equals(source) ? parse(statusJson) : null;
        boolean showSound = st != null && st.optJSONObject("error") == null && !st.isNull("night_sound") && !st.isNull("speech_enhancement");
        boolean night = showSound && st.optBoolean("night_sound", false);
        boolean speech = showSound && !"off".equals(st.optString("speech_enhancement", "off"));
        return new FavouriteStatus(now.room, now.title, now.text, false, playing, showToggle, showSound, night, speech, false);
    }

    /**
     * The same state after a tap, with what the tap said: the line under the title says what it did, or, when the library
     * answered with an error, what went wrong and what to do. The state itself is the fresh one, so a refused tap changes no button.
     */
    FavouriteStatus after(String changeJson) {
        JSONObject o = parse(changeJson);
        if (o == null) {
            return withText(NowStatus.unreadable().text);
        }
        JSONObject error = o.optJSONObject("error");
        if (error != null) {
            NowStatus n = NowStatus.fromJson(changeJson);
            return withText(n.title + " " + n.text);
        }
        String said = NowStatus.fromJson(changeJson).title;
        return o.optBoolean("ok", false) ? withText(said) : this;
    }

    /**
     * The state a play or pause press leaves, drawn from the answer alone, with no second read: when the library says it is done
     * (it pressed, or the room was in that state already) the room now plays exactly when the word is {@code play}. An error
     * changes no state: the same card with what went wrong and what to do.
     */
    FavouriteStatus afterPress(String word, String changeJson) {
        JSONObject o = parse(changeJson);
        if (o == null || o.optJSONObject("error") != null || !o.optBoolean("ok", false)) {
            return after(changeJson);
        }
        String said = NowStatus.fromJson(changeJson).title;
        return new FavouriteStatus(room, title, said, failed, "play".equals(word), showToggle, showSound, night, speech, opensApp);
    }

    private FavouriteStatus withText(String text) {
        return new FavouriteStatus(room, title, text, failed, playing, showToggle, showSound, night, speech, opensApp);
    }

    /**
     * The word the play and pause button sends: what the button says. A press says which way it goes, so a button drawn from an
     * old state can't do the opposite of its label: the library sends nothing when the room is not in the state the button was drawn for.
     */
    String playWord() {
        return playing ? "pause" : "play";
    }

    /** The word the night sound button sends: what its label says it will do. Nothing is sent if the room is not as the button was drawn. */
    String nightWord() {
        return night ? "night_off" : "night_on";
    }

    /** The word the speech enhancement button sends, with the same rule. */
    String speechWord() {
        return speech ? "speech_off" : "speech_on";
    }

    /**
     * What the tile shows: on when the room plays, off when it does not, greyed out when there is nothing to press (the TV input).
     * When the state could not be read the tile is off but can be pressed: the press opens the app.
     */
    int tileState() {
        if (failed) {
            return TILE_INACTIVE;
        }
        if (!showToggle) {
            return TILE_UNAVAILABLE;
        }
        return playing ? TILE_ACTIVE : TILE_INACTIVE;
    }

    private static JSONObject parse(String json) {
        if (json == null) {
            return null;
        }
        try {
            return new JSONObject(json);
        } catch (JSONException e) {
            return null;
        }
    }
}
