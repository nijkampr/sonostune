package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class MulticastGuardTest {
    /** A lock that counts, and that is not counted by the system either (setReferenceCounted(false)). */
    static final class FakeLock implements MulticastGuard.Lock {
        boolean held;
        int acquired;
        int released;

        @Override
        public void acquire() {
            held = true;
            acquired++;
        }

        @Override
        public void release() {
            held = false;
            released++;
        }

        @Override
        public boolean isHeld() {
            return held;
        }
    }

    @Test
    public void aSearchTakesTheLockAndLetsItGo() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        assertTrue(guard.hold());
        assertTrue(lock.held);
        assertTrue(guard.letGo());
        assertFalse(lock.held);
        assertEquals(1, lock.acquired);
        assertEquals(1, lock.released);
    }

    @Test
    public void takingItTwiceTakesItOnce() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        assertTrue(guard.hold());
        assertFalse(guard.hold());
        assertEquals(1, lock.acquired);
    }

    @Test
    public void lettingGoOfALockThatIsNotHeldDoesNothing() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        assertFalse(guard.letGo());
        guard.hold();
        assertTrue(guard.letGo());
        assertFalse("the second let-go finds nothing held", guard.letGo());
        assertEquals(1, lock.released);
    }

    @Test
    public void aLockLetGoCanBeTakenAgainBySearchesAfterIt() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        guard.hold();
        guard.letGo();
        assertTrue(guard.hold());
        assertEquals(2, lock.acquired);
    }

    @Test
    public void closingTheWindowLetsGoOfAHeldLock() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        guard.hold();
        assertTrue(guard.close());
        assertFalse(lock.held);
        assertEquals(1, lock.released);
    }

    @Test
    public void afterTheWindowIsClosedASearchThatIsStillRunningCannotTakeItAgain() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        guard.hold();
        guard.close();
        assertFalse(guard.hold());
        assertFalse(lock.held);
        assertFalse("the late let-go of that search finds nothing to do", guard.letGo());
        assertEquals(1, lock.acquired);
        assertEquals(1, lock.released);
    }

    @Test
    public void closingWhenNothingIsHeldIsFine() {
        FakeLock lock = new FakeLock();
        MulticastGuard guard = new MulticastGuard(lock);
        assertFalse(guard.close());
        assertFalse(guard.hold());
        assertEquals(0, lock.acquired);
        assertEquals(0, lock.released);
    }
}
