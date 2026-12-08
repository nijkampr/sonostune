package nl.itsrene.tune;

/**
 * Checks that a speaker address is on the home network: a private IPv4 address (10.x, 172.16 to 172.31,
 * 192.168.x) or a link-local one (169.254.x), with an optional port. Anything else is refused, so a
 * stray launch can't point the app at a server on the internet. No Android classes, so a plain JVM test can run it.
 */
final class LocalAddress {
    private LocalAddress() {}

    /** The address without spaces, or null when it is not a local network address. */
    static String clean(String address) {
        if (address == null) {
            return null;
        }
        String s = address.trim();
        String host = s;
        int colon = s.indexOf(':');
        if (colon >= 0) {
            host = s.substring(0, colon);
            if (!port(s.substring(colon + 1))) {
                return null;
            }
        }
        String[] parts = host.split("\\.", -1);
        if (parts.length != 4) {
            return null;
        }
        int[] n = new int[4];
        for (int i = 0; i < 4; i++) {
            if (parts[i].isEmpty() || parts[i].length() > 3 || !digits(parts[i])) {
                return null;
            }
            n[i] = Integer.parseInt(parts[i]);
            if (n[i] > 255) {
                return null;
            }
        }
        boolean local = n[0] == 10 || (n[0] == 172 && n[1] >= 16 && n[1] <= 31) || (n[0] == 192 && n[1] == 168) || (n[0] == 169 && n[1] == 254);
        return local ? s : null;
    }

    private static boolean port(String p) {
        if (p.isEmpty() || p.length() > 5 || !digits(p)) {
            return false;
        }
        int n = Integer.parseInt(p);
        return n >= 1 && n <= 65535;
    }

    /** Only the digits 0 to 9: Character.isDigit would also accept digits of other scripts. */
    private static boolean digits(String s) {
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < '0' || c > '9') {
                return false;
            }
        }
        return true;
    }
}
