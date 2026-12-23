package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class BackupSlotTest {
    @Test
    public void aRequestWaitsUntilItIsFinishedAndTheAnswerIsGivenOnce() {
        BackupSlot slot = new BackupSlot();
        assertEquals(BackupRules.IDLE, slot.take(0));
        assertTrue(slot.begin(BackupSlot.SAVE, "text"));
        assertEquals(BackupRules.WAITING, slot.take(1));
        assertEquals(BackupRules.WAITING, slot.take(2));
        assertEquals("text", slot.held());
        assertTrue(slot.finish(slot.number(), BackupRules.SAVED, null));
        assertNull("what was held is let go", slot.held());
        assertEquals(BackupRules.SAVED, slot.take(3));
        assertEquals(BackupRules.IDLE, slot.take(4));
        assertEquals(BackupSlot.NONE, slot.kind());
    }

    @Test
    public void aSecondRequestIsRefusedWhileOneIsOpen() {
        BackupSlot slot = new BackupSlot();
        assertTrue(slot.begin(BackupSlot.OPEN, null));
        assertFalse(slot.begin(BackupSlot.SAVE, "x"));
        assertEquals(BackupSlot.OPEN, slot.kind());
        slot.finish(slot.number(), BackupRules.CANCELLED, null);
        assertTrue(slot.begin(BackupSlot.SAVE, "x"));
    }

    @Test
    public void aReadGivesItsTextOnceAndOnlyAfterARead() {
        BackupSlot slot = new BackupSlot();
        slot.begin(BackupSlot.OPEN, null);
        slot.finish(slot.number(), BackupRules.READ, "backup text");
        assertEquals(BackupRules.READ, slot.take(0));
        assertEquals("backup text", slot.takeText());
        assertNull(slot.takeText());
        assertEquals(BackupRules.IDLE, slot.take(1));
        // text handed over with another state is dropped
        slot.begin(BackupSlot.OPEN, null);
        slot.finish(slot.number(), BackupRules.TOO_BIG, "never");
        assertEquals(BackupRules.TOO_BIG, slot.take(2));
        assertNull(slot.takeText());
    }

    @Test
    public void aLateAnswerOfAnOldRequestChangesNothing() {
        BackupSlot slot = new BackupSlot();
        slot.begin(BackupSlot.OPEN, null);
        long old = slot.number();
        assertTrue(slot.finish(old, BackupRules.UNREADABLE, null));
        slot.take(0);
        slot.begin(BackupSlot.SAVE, "t");
        // the watchdog of the first request wakes up
        assertFalse(slot.finish(old, BackupRules.UNREADABLE, null));
        assertEquals(BackupRules.WAITING, slot.take(1));
        // and a finished request is not finished twice
        assertTrue(slot.finish(slot.number(), BackupRules.SAVED, null));
        assertFalse(slot.finish(slot.number(), BackupRules.SAVE_FAILED, null));
        assertEquals(BackupRules.SAVED, slot.take(2));
    }

    @Test
    public void anAnswerForARequestNobodyMadeIsLostOnceAndThenForgotten() {
        BackupSlot slot = new BackupSlot();
        slot.lost(1000);
        assertEquals(BackupRules.LOST, slot.take(1500));
        assertEquals(BackupRules.IDLE, slot.take(1600));
        // nobody asked for a long time: it is not shown out of the blue
        slot.lost(2000);
        assertEquals(BackupRules.IDLE, slot.take(2000 + BackupRules.LOST_STAYS_MILLIS + 1));
        // while a request is open, a stray answer does not touch it
        slot.begin(BackupSlot.OPEN, null);
        slot.lost(3000);
        assertEquals(BackupRules.WAITING, slot.take(3001));
    }

    @Test
    public void aRequestThatEndsAsCancelledOrFailedLeavesNothingHeld() {
        BackupSlot slot = new BackupSlot();
        slot.begin(BackupSlot.SAVE, "secret text");
        slot.finish(slot.number(), BackupRules.CANCELLED, null);
        assertNull(slot.held());
        assertEquals(BackupRules.CANCELLED, slot.take(0));
        assertNull(slot.takeText());
    }
}
