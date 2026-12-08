package nl.itsrene.tune;

import android.content.Context;

/**
 * The words the notification, the widget and the tile say when the library gave none (no speaker yet, no network access, an
 * answer that could not be read, a call that took too long). They live in strings.xml; {@link #from} reads them. The plain
 * constructor is for JVM tests, which have no resources: {@code NowTextsTest} checks {@link #ENGLISH} says what strings.xml says.
 */
final class NowTexts {
    final String asking;
    final String noAddressTitle;
    final String noAddressText;
    final String noNetworkTitle;
    final String noNetworkText;
    final String unreadableTitle;
    final String unreadableText;
    final String timedOutTitle;
    final String timedOutText;
    final String errorFallback;
    final String errorTodoFallback;
    final String done;
    final String nothing;
    final String appName;

    NowTexts(String asking, String noAddressTitle, String noAddressText, String noNetworkTitle, String noNetworkText, String unreadableTitle,
             String unreadableText, String timedOutTitle, String timedOutText, String errorFallback, String errorTodoFallback, String done, String nothing, String appName) {
        this.asking = asking;
        this.noAddressTitle = noAddressTitle;
        this.noAddressText = noAddressText;
        this.noNetworkTitle = noNetworkTitle;
        this.noNetworkText = noNetworkText;
        this.unreadableTitle = unreadableTitle;
        this.unreadableText = unreadableText;
        this.timedOutTitle = timedOutTitle;
        this.timedOutText = timedOutText;
        this.errorFallback = errorFallback;
        this.errorTodoFallback = errorTodoFallback;
        this.done = done;
        this.nothing = nothing;
        this.appName = appName;
    }

    /** The same words as strings.xml, for tests (a test checks they match). */
    static final NowTexts ENGLISH = new NowTexts("Asking the speaker...", "No speaker yet", "Open sonostune and pick a speaker, then try again.",
        "Can't reach your speakers", "Allow Nearby devices (local network) for sonostune in the phone's settings, then open sonostune.",
        "Couldn't read the speaker's answer", "Tap here to try again. If it keeps happening, update sonostune.",
        "The speaker didn't answer", "Check that it is on and on your Wi-Fi, then tap here to try again.",
        "Something went wrong.", "Try again.", "Done.", "Nothing to show", "sonostune");

    static NowTexts from(Context c) {
        return new NowTexts(c.getString(R.string.widget_asking), c.getString(R.string.now_no_address_title), c.getString(R.string.now_no_address_text),
            c.getString(R.string.now_no_network_title), c.getString(R.string.now_no_network_text),
            c.getString(R.string.now_unreadable_title), c.getString(R.string.now_unreadable_text),
            c.getString(R.string.now_timed_out_title), c.getString(R.string.now_timed_out_text),
            c.getString(R.string.now_error_fallback), c.getString(R.string.now_error_todo_fallback), c.getString(R.string.now_done), c.getString(R.string.now_nothing),
            c.getString(R.string.app_name));
    }
}
