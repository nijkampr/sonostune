package nl.itsrene.tune;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;
import android.util.Log;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * The quick settings tile for the favourite room (the room last used): a tap plays or pauses it, as the tile says (it sends play or pause, so a tile drawn from an old state can't do the opposite of its label). A tile may not start a
 * foreground service, so the tap is a short background call into the library on a worker thread, in the player's process
 * (the manifest), so it works with the window closed. Every call logs how long it took (tag sonostune).
 */
public class FavouriteTile extends TileService {
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile boolean listening;
    /** What the tile showed last: a press sends the word on that state (play or pause), never a blind toggle. */
    private static volatile FavouriteStatus shown;

    @Override
    public void onStartListening() {
        listening = true;
        run(null);
    }

    @Override
    public void onStopListening() {
        listening = false;
    }

    @Override
    public void onClick() {
        FavouriteStatus s = shown;
        if (s == null) {
            // nothing was drawn yet, so there is no label to follow: read first
            run(null);
        } else if (s.failed && s.opensApp) {
            // no room, or another room at that address: the app is where to fix it
            openApp();
        } else if (s.failed) {
            // the speaker did not answer: try again
            run(null);
        } else {
            run(s.playWord());
        }
    }

    @SuppressWarnings("deprecation")
    private void openApp() {
        Intent intent = new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (Build.VERSION.SDK_INT >= 34) {
            startActivityAndCollapse(PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE));
        } else {
            startActivityAndCollapse(intent);
        }
    }

    /** Press the button, or only read when {@code command} is null; then show the state. */
    private void run(final String command) {
        final Context app = getApplicationContext();
        showBusy();
        WORKER.execute(() -> {
            long start = SystemClock.elapsedRealtime();
            FavouriteStatus s;
            try {
                s = command == null ? Favourite.refresh(app) : Favourite.act(app, command);
            } catch (Throwable t) {
                // a panic in the Rust library arrives here as an exception
                s = FavouriteStatus.unreadable();
            }
            Log.i("sonostune", "tile: " + (command == null ? "read" : command) + " took " + (SystemClock.elapsedRealtime() - start) + " ms");
            final FavouriteStatus shown = s;
            main.post(() -> show(shown));
        });
    }

    /** While a call runs the tile is greyed out and says so, so a second tap can't arrive and the person sees something is happening. */
    private void showBusy() {
        Tile tile = getQsTile();
        if (tile == null || !listening) {
            return;
        }
        tile.setState(Tile.STATE_UNAVAILABLE);
        if (Build.VERSION.SDK_INT >= 29) {
            tile.setSubtitle(getString(R.string.widget_asking));
        }
        tile.updateTile();
    }

    private void show(FavouriteStatus s) {
        shown = s;
        Tile tile = getQsTile();
        if (tile == null || !listening) {
            return;
        }
        int state = s.tileState();
        tile.setState(state == FavouriteStatus.TILE_ACTIVE ? Tile.STATE_ACTIVE : state == FavouriteStatus.TILE_INACTIVE ? Tile.STATE_INACTIVE : Tile.STATE_UNAVAILABLE);
        tile.setLabel(s.room.isEmpty() ? getString(R.string.tile_label) : s.room);
        tile.setIcon(Icon.createWithResource(this, R.drawable.ic_tile));
        if (Build.VERSION.SDK_INT >= 29) {
            tile.setSubtitle(s.failed ? s.title : s.text.isEmpty() ? s.title : s.text);
        }
        tile.updateTile();
    }
}
