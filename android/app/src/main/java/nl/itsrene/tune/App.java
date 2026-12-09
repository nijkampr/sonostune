package nl.itsrene.tune;

import android.app.Application;

/** Runs first in every process of the app (the window's and the player's): picks the language and hands {@link NowStatus} its words from strings.xml. */
public final class App extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        // before any message is made, in the window's process and the player's: both speak the phone's language (or the one picked in the window)
        Bridge.language(java.util.Locale.getDefault().toLanguageTag(), getFilesDir().getAbsolutePath());
        NowStatus.texts = NowTexts.from(this);
    }
}
