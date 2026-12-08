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

    private LinkKind() {}

    /**
     * @param wifiEnabled the Wi-Fi switch is on
     * @param wifiConnected the phone is joined to a Wi-Fi network
     * @param vpn a VPN is on
     */
    static int of(boolean wifiEnabled, boolean wifiConnected, boolean vpn) {
        if (!wifiEnabled) {
            return WIFI_OFF;
        }
        if (!wifiConnected) {
            return NOT_ON_WIFI;
        }
        return vpn ? WIFI_AND_VPN : WIFI;
    }
}
