package nl.itsrene.tune;

import org.json.JSONException;
import org.json.JSONObject;

/**
 * What a profile from a shortcut or a tag said (#145), as one line to show: the library's own words, from its JSON (the answer of a
 * change, or its error with what to do). No Android classes in here, so a plain JVM test can run it.
 */
final class ProfileResult {
    private ProfileResult() {}

    /** The line to show for the library's answer. An answer that is not JSON is an unreadable one, which says to open the app. */
    static String say(String json) {
        if (json == null) {
            return unreadable();
        }
        try {
            JSONObject o = new JSONObject(json);
            NowStatus n = NowStatus.fromJson(json);
            if (o.optJSONObject("error") != null) {
                return (n.title + " " + n.text).trim();
            }
            return o.optBoolean("ok", false) ? n.title : unreadable();
        } catch (JSONException e) {
            return unreadable();
        }
    }

    /** Fixed words, like the widget's labels: the library gave no answer we can read. */
    static final String UNREADABLE = "Couldn't switch the profile. Open sonostune and try again.";

    private static String unreadable() {
        return UNREADABLE;
    }
}
