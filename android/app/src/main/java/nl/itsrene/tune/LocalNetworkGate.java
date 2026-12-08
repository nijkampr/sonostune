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
    /** Which question {@link #pending} is. An answer for an older question (a window that is gone) must not release a newer one. */
    private static long generation;

    private LocalNetworkGate() {}

    /** A question is about to be shown: searches wait for its answer. Returns its number. Asking again while one waits is the same question. */
    static synchronized long expect() {
        if (pending == null) {
            pending = new CountDownLatch(1);
            generation++;
        }
        return generation;
    }

    /** The question {@code question} is answered (yes or no): the searches that wait go on. An answer to an older question changes nothing. */
    static synchronized void answered(long question) {
        if (pending != null && question == generation) {
            release();
        }
    }

    /** No question is wanted any more (its window is gone, or none is needed): the searches that wait go on, whichever question it was. */
    static synchronized void releaseAll() {
        release();
    }

    private static void release() {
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
