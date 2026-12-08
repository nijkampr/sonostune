package nl.itsrene.tune;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.After;
import org.junit.Test;

public class LocalNetworkGateTest {
    @After
    public void clear() {
        LocalNetworkGate.answered();
    }

    @Test
    public void aSearchDoesNotWaitWhenNothingIsAsked() throws Exception {
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void aSearchWaitsWhileTheQuestionIsOpenAndGoesOnWhenItIsAnswered() throws Exception {
        LocalNetworkGate.expect();
        assertTrue(LocalNetworkGate.waiting());
        assertFalse("no answer yet", LocalNetworkGate.await(20));
        LocalNetworkGate.answered();
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void aWaitingSearchIsReleasedByAnAnswerFromAnotherThread() throws Exception {
        LocalNetworkGate.expect();
        Thread person = new Thread(() -> {
            try {
                Thread.sleep(50);
            } catch (InterruptedException ignored) {
            }
            LocalNetworkGate.answered();
        });
        person.start();
        assertTrue(LocalNetworkGate.await(10_000));
        person.join();
    }

    @Test
    public void askingTwiceIsOneQuestionAndOneAnswerEndsIt() throws Exception {
        LocalNetworkGate.expect();
        LocalNetworkGate.expect();
        LocalNetworkGate.answered();
        assertFalse(LocalNetworkGate.waiting());
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void anAnswerWithNoQuestionIsHarmless() throws Exception {
        LocalNetworkGate.answered();
        assertTrue(LocalNetworkGate.await(5_000));
    }

    @Test
    public void theWaitHasAnEnd() {
        assertTrue(LocalNetworkGate.MAX_WAIT_MS > 0 && LocalNetworkGate.MAX_WAIT_MS <= 300_000);
    }
}
