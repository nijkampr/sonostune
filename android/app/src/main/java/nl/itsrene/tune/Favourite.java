package nl.itsrene.tune;

import android.content.Context;

import java.io.File;

/**
 * The widget's and the tile's way into the Rust library: one command for the favourite room, which is the room last used
 * (the one the window kept in the settings folder). Reads only: this process never saves the speaker. Every call talks to
 * the network, so never call these on the main thread.
 */
final class Favourite {
    private Favourite() {}

    /**
     * The settings folder. The window sets it in android_main to the same place (the app's files folder, then "sonostune"),
     * but this process never runs that, so it is passed on every call.
     */
    static String folder(Context context) {
        return new File(context.getFilesDir(), "sonostune").getPath();
    }

    /** What the favourite room plays now; the night sound and speech switches too when it plays the TV. */
    static FavouriteStatus refresh(Context context) {
        if (!Finder.localNetworkAllowed(context)) {
            return FavouriteStatus.noLocalNetwork();
        }
        String folder = folder(context);
        String now = Bridge.favourite(folder, "now");
        String status = FavouriteStatus.wantsSound(now) ? Bridge.favourite(folder, "status") : null;
        return FavouriteStatus.from(now, status);
    }

    /**
     * Press play or pause for the tile and draw what it leaves from the answer, with no read after it: the library already read the
     * room before it pressed, and the tile reads again the next time the panel opens.
     */
    static FavouriteStatus press(Context context, FavouriteStatus drawn, String word) {
        if (!Finder.localNetworkAllowed(context)) {
            return FavouriteStatus.noLocalNetwork();
        }
        return drawn.afterPress(word, Bridge.favourite(folder(context), word));
    }

    /**
     * A profile from a shortcut on the app icon (#145), applied to the favourite room: the line to show. The home network must be allowed
     * (Android 17), or the line says to open the app. Never call this on the main thread.
     */
    static String profile(Context context, String name) {
        if (!Finder.localNetworkAllowed(context)) {
            return noNetworkLine();
        }
        return ProfileResult.say(Bridge.profile(folder(context), name));
    }

    /** The link on a tapped tag (#145), checked in full by the library, then applied to the room it names: the line to show. */
    static String tag(Context context, String link) {
        if (!Finder.localNetworkAllowed(context)) {
            return noNetworkLine();
        }
        return ProfileResult.say(Bridge.tag(folder(context), link));
    }

    private static String noNetworkLine() {
        NowStatus n = NowStatus.noLocalNetwork();
        return (n.title + " " + n.text).trim();
    }

    /** Press a button (play, pause, louder, quieter, night_on, night_off, speech_on, speech_off), then read the state again. */
    static FavouriteStatus act(Context context, String command) {
        if (!Finder.localNetworkAllowed(context)) {
            return FavouriteStatus.noLocalNetwork();
        }
        String done = Bridge.favourite(folder(context), command);
        return refresh(context).after(done);
    }
}
