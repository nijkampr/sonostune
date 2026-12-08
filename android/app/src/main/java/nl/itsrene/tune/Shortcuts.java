package nl.itsrene.tune;

import android.content.Context;
import android.content.Intent;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.graphics.drawable.Icon;
import android.util.Log;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/**
 * The long-press shortcuts on the app icon (#145): one for each profile, the built-in ones first, then the ones the person saved. Each starts
 * {@link ProfileActivity}, which applies the profile to the favourite room with the app closed. They are made from the settings folder, so the
 * list follows the profiles as the window leaves the screen. The rules for the list are in {@link #pick} and {@link #label}; no Android
 * classes in those, so a plain JVM test can run them.
 */
final class Shortcuts {
    private Shortcuts() {}

    /** The names in {@code lines} (one per line, from the library), without blanks or repeats, at most {@code max}. */
    static List<String> pick(String lines, int max) {
        List<String> names = new ArrayList<>();
        if (lines == null) {
            return names;
        }
        for (String line : lines.split("\n")) {
            String name = line.trim();
            if (!name.isEmpty() && !names.contains(name) && names.size() < max) {
                names.add(name);
            }
        }
        return names;
    }

    /** What the icon's menu shows for a profile: its name with a capital letter ("film" is "Film"). */
    static String label(String name) {
        return name.isEmpty() ? name : name.substring(0, 1).toUpperCase(Locale.ROOT) + name.substring(1);
    }

    /** The longest part of a shortcut's id that comes from the profile's name. */
    static final int ID_NAME_MAX = 40;

    /**
     * The shortcut's id for a profile. The name part is cut at {@link #ID_NAME_MAX} characters (never between the halves of one
     * character); a cut name gets a short number from the whole name after it, so two long names with the same start stay two shortcuts.
     */
    static String id(String name) {
        if (name.length() <= ID_NAME_MAX) {
            return "profile-" + name;
        }
        int end = ID_NAME_MAX;
        if (Character.isHighSurrogate(name.charAt(end - 1))) {
            end--;
        }
        return "profile-" + name.substring(0, end) + "-" + Integer.toHexString(name.hashCode());
    }

    private static final java.util.concurrent.ExecutorService WORKER = java.util.concurrent.Executors.newSingleThreadExecutor();

    /** {@link #publish} off the main thread, one after the other. */
    static void publishAsync(final Context context) {
        final Context app = context.getApplicationContext();
        WORKER.execute(() -> publish(app));
    }

    /** Make the shortcuts again. Reads files only, no network; the window calls it from a worker thread. */
    static void publish(Context context) {
        try {
            ShortcutManager manager = context.getSystemService(ShortcutManager.class);
            if (manager == null) {
                return;
            }
            List<String> names = pick(Bridge.profileNames(Favourite.folder(context)), manager.getMaxShortcutCountPerActivity());
            List<ShortcutInfo> shortcuts = new ArrayList<>();
            for (int i = 0; i < names.size(); i++) {
                String name = names.get(i);
                Intent intent = new Intent(ProfileActivity.ACTION).setClass(context, ProfileActivity.class).putExtra(ProfileActivity.EXTRA_PROFILE, name);
                shortcuts.add(new ShortcutInfo.Builder(context, id(name))
                    .setShortLabel(label(name))
                    .setLongLabel(context.getString(R.string.shortcut_long, label(name)))
                    .setIcon(Icon.createWithResource(context, R.drawable.ic_tile))
                    .setIntent(intent)
                    .setRank(i)
                    .build());
            }
            manager.setDynamicShortcuts(shortcuts);
        } catch (Throwable e) {
            // (an UnsatisfiedLinkError too) no shortcuts is a small loss: the app works as before. Rate limits and a launcher that is not ready end up here too.
            Log.w("sonostune", "the shortcuts could not be made: " + e.getClass().getSimpleName());
        }
    }
}
