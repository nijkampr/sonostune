package nl.itsrene.tune;

/**
 * Holds Android's multicast lock for the Rust side. Android drops the answers to a search for speakers unless an app holds
 * this lock, and the lock costs battery, so it is held for a search only. The Rust side counts the searches that overlap
 * and calls here for the first and the last one. This class makes sure that letting go is always safe: letting go
 * of a lock that is not held does nothing, and once the window is closed ({@link #close}) the lock is never taken again.
 * No Android classes, so a plain JVM test can run it.
 */
final class MulticastGuard {
    /** What the real lock (a WifiManager.MulticastLock, not counting) does. */
    interface Lock {
        void acquire();

        void release();

        boolean isHeld();
    }

    private final Lock lock;
    private boolean closed;

    MulticastGuard(Lock lock) {
        this.lock = lock;
    }

    /** Take the lock. True when it was taken now; false when it is held already, or the window is closed. */
    synchronized boolean hold() {
        if (closed || lock.isHeld()) {
            return false;
        }
        lock.acquire();
        return true;
    }

    /** Let the lock go. True when it was held and is let go now. */
    synchronized boolean letGo() {
        if (!lock.isHeld()) {
            return false;
        }
        lock.release();
        return true;
    }

    /** The window is closed: let the lock go, and never take it again. True when it was held. */
    synchronized boolean close() {
        closed = true;
        return letGo();
    }
}
