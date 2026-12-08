package nl.itsrene.tune;

/**
 * The two calls into the Rust library that work without the window. Each takes the speaker's address and
 * gives back one line of JSON, the same as `sonostune now --json` and `sonostune pause --json`.
 * They talk to the network: never call them on the main thread.
 */
final class Bridge {
    static {
        // the library is already loaded when the window is open; loading it again does nothing
        System.loadLibrary("sonostune_android");
    }

    private Bridge() {}

    /** The window's activity is being created: remember how many have been destroyed so far, before the Rust side starts. */
    static native void windowCreated();

    /** The window's activity is being destroyed: the Rust side puts the speaker back and ends the window's process. */
    static native void windowGone();

    static native String now(String address);

    static native String pause(String address);
}
