package nl.itsrene.tune;

import android.content.Context;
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
 * The quick settings tile for the favourite room (the room last used): a tap plays or pauses it. A tile may not start a
 * foreground service, so the tap is a short background call into the library on a worker thread, in the player's process
 * (the manifest), so it works with the window closed. Every call logs how long it took (tag sonostune).
 */
public class FavouriteTile extends TileService {
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile boolean listening;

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
        run("toggle");
    }

    /** Press the button, or only read when {@code command} is null; then show the state. */
    private void run(final String command) {
        final Context app = getApplicationContext();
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

    private void show(FavouriteStatus s) {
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
