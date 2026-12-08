package nl.itsrene.tune;

/**
 * What the phone is connected to, as the number the Rust side reads (Link::from_code in src/app/find.rs: keep the two
 * in step). No Android classes, so a plain JVM test can run it.
 */
final class LinkKind {
    static final int UNKNOWN = 0;
    static final int WIFI = 1;
    static final int WIFI_AND_VPN = 2;
    static final int NOT_ON_WIFI = 3;
    static final int WIFI_OFF = 4;
    /** On Wi-Fi, but Android 17 keeps this app off the home network until the person allows it. */
    static final int NO_LOCAL_NETWORK = 5;

    private LinkKind() {}

    /**
     * @param wifiEnabled the Wi-Fi switch is on
     * @param wifiConnected the phone is joined to a Wi-Fi network
     * @param vpn a VPN is on
     * @param localNetworkAllowed the app may reach devices on the home network (always true before Android 17)
     */
    static int of(boolean wifiEnabled, boolean wifiConnected, boolean vpn, boolean localNetworkAllowed) {
        if (!wifiEnabled) {
            return WIFI_OFF;
        }
        if (!wifiConnected) {
            return NOT_ON_WIFI;
        }
        // a blocked app sees no speakers, and a VPN or a guest network is the wrong thing to blame
        if (!localNetworkAllowed) {
            return NO_LOCAL_NETWORK;
        }
        return vpn ? WIFI_AND_VPN : WIFI;
    }
}
