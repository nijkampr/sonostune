package nl.itsrene.tune;

/**
 * Which microphone the phone listens with, for the name shown before measuring (#38). No Android classes: the numbers
 * are {@code AudioDeviceInfo}'s types, and a plain JVM test runs it. The system picks the real input itself; this only
 * says the same thing in words (a headset that is plugged in takes over from the phone's own microphone).
 */
final class MicInput {
    private MicInput() {}

    static final int TYPE_WIRED_HEADSET = 3;
    static final int TYPE_USB_DEVICE = 11;
    static final int TYPE_BUILTIN_MIC = 15;
    static final int TYPE_USB_HEADSET = 22;

    /**
     * The microphone in use as "kind|name": kind is builtin, headset or usb (the Rust side words them), name is the
     * phone's own name for the device. Null when no input is listed. A bar in a name is replaced, as it splits the two.
     */
    static String pick(int[] types, String[] products) {
        String best = null;
        int bestRank = 0;
        for (int i = 0; i < types.length; i++) {
            int rank = rank(types[i]);
            if (rank > bestRank) {
                bestRank = rank;
                String name = products != null && i < products.length && products[i] != null ? products[i] : "";
                best = kind(types[i]) + "|" + name.replace('|', ' ').trim();
            }
        }
        return best;
    }

    private static int rank(int type) {
        switch (type) {
            case TYPE_WIRED_HEADSET:
                return 4;
            case TYPE_USB_HEADSET:
                return 3;
            case TYPE_USB_DEVICE:
                return 2;
            case TYPE_BUILTIN_MIC:
                return 1;
            default:
                return 0;
        }
    }

    private static String kind(int type) {
        switch (type) {
            case TYPE_WIRED_HEADSET:
                return "headset";
            case TYPE_USB_HEADSET:
            case TYPE_USB_DEVICE:
                return "usb";
            default:
                return "builtin";
        }
    }
}
