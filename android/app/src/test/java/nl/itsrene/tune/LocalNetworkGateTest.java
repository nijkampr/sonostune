package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertTrue;

import org.junit.After;
import org.junit.Test;

public class LocalNetworkGateTest {
    @After
    public void clear() {
        LocalNetworkGate.releaseAll();
    }

    @Test
    public void aSearchDoesNotWaitWhenNothingIsAsked() throws Exception {
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void aSearchWaitsWhileTheQuestionIsOpenAndGoesOnWhenItIsAnswered() throws Exception {
        long q = LocalNetworkGate.expect();
        assertTrue(LocalNetworkGate.waiting());
        assertFalse("no answer yet", LocalNetworkGate.await(20));
        LocalNetworkGate.answered(q);
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void aWaitingSearchIsReleasedByAnAnswerFromAnotherThread() throws Exception {
        final long q = LocalNetworkGate.expect();
        Thread person = new Thread(() -> {
            try {
                Thread.sleep(50);
            } catch (InterruptedException ignored) {
            }
            LocalNetworkGate.answered(q);
        });
        person.start();
        assertTrue(LocalNetworkGate.await(10_000));
        person.join();
    }

    @Test
    public void askingTwiceIsOneQuestionAndOneAnswerEndsIt() throws Exception {
        long first = LocalNetworkGate.expect();
        assertEquals(first, LocalNetworkGate.expect());
        LocalNetworkGate.answered(first);
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void anAnswerWithNoQuestionIsHarmless() throws Exception {
        LocalNetworkGate.answered(1);
        LocalNetworkGate.releaseAll();
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void anOldQuestionsAnswerDoesNotReleaseANewOne() throws Exception {
        long old = LocalNetworkGate.expect();
        LocalNetworkGate.answered(old);
        long fresh = LocalNetworkGate.expect();
        assertNotEquals(old, fresh);
        // a late, empty result of the old window arrives
        LocalNetworkGate.answered(old);
        assertTrue(LocalNetworkGate.waiting());
        assertFalse(LocalNetworkGate.await(20));
        LocalNetworkGate.answered(fresh);
        assertFalse(LocalNetworkGate.waiting());
    }

    @Test
    public void aClosedWindowReleasesWhateverIsWaiting() throws Exception {
        LocalNetworkGate.expect();
        LocalNetworkGate.releaseAll();
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void theWaitHasAnEnd() {
        assertTrue(LocalNetworkGate.MAX_WAIT_MS > 0 && LocalNetworkGate.MAX_WAIT_MS <= 300_000);
    }
}
