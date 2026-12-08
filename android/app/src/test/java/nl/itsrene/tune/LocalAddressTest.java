package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class LocalAddressTest {
    @Test
    public void homeNetworkAddressesPass() {
        for (String ok : new String[] {"192.168.1.20", "192.168.1.20:1400", "10.0.2.2", "10.255.255.255", "172.16.0.1", "172.31.255.1", "169.254.10.3"}) {
            assertEquals(ok, LocalAddress.clean(ok));
        }
    }

    @Test
    public void spacesAroundAreDropped() {
        assertEquals("192.168.1.20", LocalAddress.clean("  192.168.1.20 \n"));
    }

    @Test
    public void addressesOutsideTheHomeNetworkAreRefused() {
        for (String bad : new String[] {"8.8.8.8", "172.15.0.1", "172.32.0.1", "192.169.1.1", "169.255.1.1", "11.0.0.1", "127.0.0.1", "0.0.0.0", "example.com", "192.168.1.20.evil.com"}) {
            assertNull(bad, LocalAddress.clean(bad));
        }
    }

    @Test
    public void malformedTextIsRefused() {
        for (String bad : new String[] {null, "", " ", "192.168.1", "192.168.1.256", "192.168.1.-1", "192.168.1.", "192.168.1.20:", "192.168.1.20:0", "192.168.1.20:65536", "192.168.1.20:80a", "192.168.1.20:1:2", "192.168.1.2 0", "192.168.0001.1", "192.168.1.20/path", "http://192.168.1.20"}) {
            assertNull(bad, LocalAddress.clean(bad));
        }
    }

    @Test
    public void digitsOfOtherScriptsAreRefused() {
        // Arabic-Indic digit one: Character.isDigit says yes, a plain address does not
        assertNull(LocalAddress.clean("" + (char) 0x0661 + "92.168.1.20"));
    }
}
