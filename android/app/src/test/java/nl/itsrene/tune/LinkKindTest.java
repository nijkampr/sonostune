package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class LinkKindTest {
    @Test
    public void theNumbersAreTheOnesTheRustSideReads() {
        // src/app/find.rs: Link::from_code
        assertEquals(0, LinkKind.UNKNOWN);
        assertEquals(1, LinkKind.WIFI);
        assertEquals(2, LinkKind.WIFI_AND_VPN);
        assertEquals(3, LinkKind.NOT_ON_WIFI);
        assertEquals(4, LinkKind.WIFI_OFF);
    }

    @Test
    public void wifiSwitchedOffIsTheFirstThingToSay() {
        // whatever else is going on, speakers need Wi-Fi
        assertEquals(LinkKind.WIFI_OFF, LinkKind.of(false, false, false));
        assertEquals(LinkKind.WIFI_OFF, LinkKind.of(false, false, true));
        assertEquals(LinkKind.WIFI_OFF, LinkKind.of(false, true, true));
    }

    @Test
    public void wifiOnButNotJoinedIsNotOnWifi() {
        assertEquals(LinkKind.NOT_ON_WIFI, LinkKind.of(true, false, false));
        assertEquals(LinkKind.NOT_ON_WIFI, LinkKind.of(true, false, true));
    }

    @Test
    public void aVpnOnWifiIsNamed() {
        assertEquals(LinkKind.WIFI_AND_VPN, LinkKind.of(true, true, true));
    }

    @Test
    public void plainWifiIsWifi() {
        assertEquals(LinkKind.WIFI, LinkKind.of(true, true, false));
    }
}
