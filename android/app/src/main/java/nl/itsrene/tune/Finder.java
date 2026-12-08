package nl.itsrene.tune;

import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.nsd.NsdManager;
import android.net.wifi.WifiManager;
import android.util.Log;

import java.util.List;

/**
 * What the Rust side needs from the phone to find speakers (see src/app/find.rs): the multicast lock, the speakers'
 * own announcements and what the phone is connected to. The window's process only: it starts in onCreate and stops
 * in onDestroy. A call that fails is logged and answered as "nothing", and a search then carries on without it.
 */
final class Finder {
    private static final String TAG = "sonostune";
    private static volatile Finder current;

    private final Context context;
    private final MulticastGuard guard;
    private final boolean withoutLock;

    private Finder(Context context, boolean withoutLock) {
        this.context = context;
        this.withoutLock = withoutLock;
        WifiManager wifi = (WifiManager) context.getSystemService(Context.WIFI_SERVICE);
        if (wifi == null) {
            this.guard = null;
            return;
        }
        final WifiManager.MulticastLock lock = wifi.createMulticastLock("sonostune");
        // the Rust side counts the searches; one release must be enough
        lock.setReferenceCounted(false);
        this.guard = new MulticastGuard(new MulticastGuard.Lock() {
            @Override
            public void acquire() {
                lock.acquire();
            }

            @Override
            public void release() {
                lock.release();
            }

            @Override
            public boolean isHeld() {
                return lock.isHeld();
            }
        });
    }

    /** The window is created. {@code withoutLock}: a debug build asked to search without the lock, to see what it changes. */
    static void start(Context context, boolean withoutLock) {
        current = new Finder(context.getApplicationContext(), withoutLock);
    }

    /** The window is destroyed: let the lock go, whatever a search still running thinks. */
    static void stop() {
        Finder f = current;
        current = null;
        if (f != null && f.guard != null && f.guard.close()) {
            Log.i(TAG, "multicast lock released (the window closed)");
        }
    }

    /** Wait for the question about the home network, at most {@link LocalNetworkGate#MAX_WAIT_MS}. Runs on the search's own thread. */
    static void awaitLocalNetwork() {
        try {
            if (!LocalNetworkGate.await(LocalNetworkGate.MAX_WAIT_MS)) {
                Log.w(TAG, "the question about the home network got no answer in time");
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    // The three calls below are made by the Rust side, by name, through Bridge. They run on its search thread.

    static void multicast(boolean on) {
        Finder f = current;
        if (f == null || f.guard == null) {
            return;
        }
        try {
            if (on) {
                if (f.withoutLock) {
                    Log.i(TAG, "multicast lock skipped (asked for in this debug build)");
                } else if (f.guard.hold()) {
                    Log.i(TAG, "multicast lock held");
                }
            } else if (f.guard.letGo()) {
                Log.i(TAG, "multicast lock released");
            }
        } catch (RuntimeException e) {
            // for example the permission is missing: the search goes on without the lock
            Log.w(TAG, "multicast lock: " + e);
        }
    }

    /** The addresses, one per line, or null when the phone can't look. */
    static String serviceAddresses(int waitMs) {
        Finder f = current;
        if (f == null) {
            return null;
        }
        try {
            NsdManager nsd = (NsdManager) f.context.getSystemService(Context.NSD_SERVICE);
            if (nsd == null) {
                return null;
            }
            List<String> found = new ServiceBrowser(nsd).browse(waitMs);
            Log.i(TAG, "speakers announcing themselves: " + found.size());
            return String.join("\n", found);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            return null;
        } catch (RuntimeException e) {
            Log.w(TAG, "looking for announcements: " + e);
            return null;
        }
    }

    /** May the app reach the home network? Always before Android 17; from there the person has to allow it. */
    static boolean localNetworkAllowed(Context context) {
        return !PlayerRules.needsLocalNetworkPermission(Build.VERSION.SDK_INT)
                || context.checkSelfPermission(MainActivity.LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED;
    }

    /** What the phone is connected to, as a {@link LinkKind} number. */
    @SuppressWarnings("deprecation") // getAllNetworks: the one way to see a VPN next to the Wi-Fi it runs over
    static int link() {
        Finder f = current;
        if (f == null) {
            return LinkKind.UNKNOWN;
        }
        try {
            WifiManager wifi = (WifiManager) f.context.getSystemService(Context.WIFI_SERVICE);
            ConnectivityManager connectivity = (ConnectivityManager) f.context.getSystemService(Context.CONNECTIVITY_SERVICE);
            if (wifi == null || connectivity == null) {
                return LinkKind.UNKNOWN;
            }
            boolean wifiConnected = false;
            boolean vpn = false;
            for (Network n : connectivity.getAllNetworks()) {
                NetworkCapabilities c = connectivity.getNetworkCapabilities(n);
                if (c == null) {
                    continue;
                }
                wifiConnected |= c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI);
                vpn |= c.hasTransport(NetworkCapabilities.TRANSPORT_VPN);
            }
            return LinkKind.of(wifi.isWifiEnabled(), wifiConnected, vpn, localNetworkAllowed(f.context));
        } catch (RuntimeException e) {
            Log.w(TAG, "network state: " + e);
            return LinkKind.UNKNOWN;
        }
    }
}
