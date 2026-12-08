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
        // a read when the panel opens keeps what the tile shows: it is greyed out only for a press
        run(null, null, false);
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
            run(null, null, true);
        } else if (s.failed && s.opensApp) {
            // no room, or another room at that address: the app is where to fix it
            openApp();
        } else if (s.failed) {
            // the speaker did not answer: try again
            run(null, null, true);
        } else {
            run(s, s.playWord(), true);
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

    /**
     * Press the button ({@code word} is play or pause, from what {@code drawn} showed) and show what it leaves, or only read when
     * {@code word} is null. {@code busy} greys the tile out while the call runs: a press does it, the read at panel open does not.
     */
    private void run(final FavouriteStatus drawn, final String word, boolean busy) {
        final Context app = getApplicationContext();
        if (busy) {
            showBusy();
        }
        WORKER.execute(() -> {
            long start = SystemClock.elapsedRealtime();
            FavouriteStatus s;
            try {
                s = word == null ? Favourite.refresh(app) : Favourite.press(app, drawn, word);
            } catch (Throwable t) {
                // a panic in the Rust library arrives here as an exception
                s = FavouriteStatus.unreadable();
            }
            Log.i("sonostune", "tile: " + (word == null ? "read" : word) + " took " + (SystemClock.elapsedRealtime() - start) + " ms");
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
