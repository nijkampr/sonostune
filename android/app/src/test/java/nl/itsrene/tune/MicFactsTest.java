package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class MicFactsTest {
    private static final float UNKNOWN = -Float.MAX_VALUE;

    @Test
    public void everyNumberIsInItsOwnPlace() {
        assertEquals("1|-37.0|28.5|120.0|100.0:-1.5,1000.0:0.0", MicFacts.line(1, -37f, 28.5f, 120f, new float[] {100f, 1000f}, new float[] {-1.5f, 0f}));
    }

    @Test
    public void whatThePhoneDoesNotKnowIsADash() {
        assertEquals("3|-|-|-|", MicFacts.line(3, UNKNOWN, UNKNOWN, Float.NaN, new float[0], new float[0]));
    }

    @Test
    public void aPointWithoutBothNumbersIsLeftOut() {
        assertEquals("1|-|-|-|200.0:1.0", MicFacts.line(1, UNKNOWN, UNKNOWN, UNKNOWN, new float[] {100f, 200f, 300f}, new float[] {UNKNOWN, 1f}));
    }
}
