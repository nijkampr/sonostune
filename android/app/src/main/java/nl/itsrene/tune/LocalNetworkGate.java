package nl.itsrene.tune;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;

/**
 * The question about the home network (Android 17 and newer) is on screen while the Rust side may already be searching. A
 * search that starts in that time waits here for the answer, so the first search after the person says Allow works, and
 * one after No finds nothing at once. No Android classes, so a plain JVM test can run it.
 */
final class LocalNetworkGate {
    /** A search never waits longer than this for an answer: a person who walked away does not hang it for good. */
    static final long MAX_WAIT_MS = 120_000;

    private static CountDownLatch pending;

    private LocalNetworkGate() {}

    /** A question is about to be shown: searches wait for its answer. Asking twice is one question. */
    static synchronized void expect() {
        if (pending == null) {
            pending = new CountDownLatch(1);
        }
    }

    /** The question is answered (yes or no), or it is gone with its window: the searches that wait go on. */
    static synchronized void answered() {
        if (pending != null) {
            pending.countDown();
            pending = null;
        }
    }

    /** Is a question waiting for its answer? */
    static synchronized boolean waiting() {
        return pending != null;
    }

    /** Wait for the answer, at most {@code ms}. True at once when no question is waiting, false when the time ran out. */
    static boolean await(long ms) throws InterruptedException {
        CountDownLatch latch;
        synchronized (LocalNetworkGate.class) {
            latch = pending;
        }
        return latch == null || latch.await(ms, TimeUnit.MILLISECONDS);
    }
}
