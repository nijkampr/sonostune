package nl.itsrene.tune;

import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.os.Build;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * Looks for the speakers' own announcements on the home network: Sonos speakers announce themselves as
 * "_sonos._tcp" (Bonjour). A sub or a surround speaker announces itself too; the Rust side asks the room layout
 * and never lists those as rooms. One browse per call, over when the time is up. Only addresses on the home network
 * (LocalAddress) are given back.
 */
final class ServiceBrowser {
    /** The type to look for. */
    static final String SERVICE = "_sonos._tcp";

    private final NsdManager nsd;
    private final ArrayDeque<NsdServiceInfo> waiting = new ArrayDeque<>();
    private final Set<String> addresses = new LinkedHashSet<>();
    // older Android versions resolve one service at a time and answer the second with an error
    private boolean resolving;
    private boolean over;

    ServiceBrowser(NsdManager nsd) {
        this.nsd = nsd;
    }

    /** The addresses of the announcing speakers, after looking for {@code waitMs} milliseconds at most. */
    List<String> browse(int waitMs) throws InterruptedException {
        final CountDownLatch failed = new CountDownLatch(1);
        NsdManager.DiscoveryListener listener = new NsdManager.DiscoveryListener() {
            @Override
            public void onDiscoveryStarted(String serviceType) {}

            @Override
            public void onServiceFound(NsdServiceInfo service) {
                found(service);
            }

            @Override
            public void onServiceLost(NsdServiceInfo service) {}

            @Override
            public void onDiscoveryStopped(String serviceType) {}

            @Override
            public void onStartDiscoveryFailed(String serviceType, int errorCode) {
                failed.countDown();
            }

            @Override
            public void onStopDiscoveryFailed(String serviceType, int errorCode) {}
        };
        nsd.discoverServices(SERVICE, NsdManager.PROTOCOL_DNS_SD, listener);
        try {
            // ends early only when the browse could not start; otherwise the whole time is used
            failed.await(waitMs, TimeUnit.MILLISECONDS);
        } finally {
            synchronized (this) {
                over = true;
                waiting.clear();
            }
            try {
                nsd.stopServiceDiscovery(listener);
            } catch (IllegalArgumentException notRunning) {
                // the browse never started: nothing to stop
            }
        }
        synchronized (this) {
            return new ArrayList<>(addresses);
        }
    }

    private synchronized void found(NsdServiceInfo service) {
        if (!over) {
            waiting.add(service);
            resolveNext();
        }
    }

    /** Ask for the address of the next service waiting, when none is being asked about. */
    private void resolveNext() {
        if (resolving || over) {
            return;
        }
        NsdServiceInfo next = waiting.poll();
        if (next == null) {
            return;
        }
        resolving = true;
        try {
            nsd.resolveService(next, new NsdManager.ResolveListener() {
                @Override
                public void onResolveFailed(NsdServiceInfo service, int errorCode) {
                    resolved(null);
                }

                @Override
                public void onServiceResolved(NsdServiceInfo service) {
                    resolved(service);
                }
            });
        } catch (RuntimeException refused) {
            resolved(null);
        }
    }

    private synchronized void resolved(NsdServiceInfo service) {
        resolving = false;
        if (service != null && !over) {
            for (String address : hostsOf(service)) {
                String clean = LocalAddress.clean(address);
                if (clean != null) {
                    addresses.add(clean);
                }
            }
        }
        resolveNext();
    }

    @SuppressWarnings("deprecation") // getHost: the only way before Android 14
    private static List<String> hostsOf(NsdServiceInfo service) {
        List<String> out = new ArrayList<>();
        if (Build.VERSION.SDK_INT >= 34) {
            for (InetAddress a : service.getHostAddresses()) {
                if (a instanceof Inet4Address) {
                    out.add(a.getHostAddress());
                }
            }
        } else if (service.getHost() instanceof Inet4Address) {
            out.add(service.getHost().getHostAddress());
        }
        return out;
    }
}
