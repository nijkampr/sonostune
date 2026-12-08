package nl.itsrene.tune;

import android.app.Application;

/** Runs first in every process of the app (the window's and the player's): hands {@link NowStatus} its words from strings.xml. */
public final class App extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        NowStatus.texts = NowTexts.from(this);
    }
}
