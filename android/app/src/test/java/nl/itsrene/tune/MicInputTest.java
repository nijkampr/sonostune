package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import org.junit.Test;

public class MicInputTest {
    @Test
    public void thePhonesOwnMicrophoneIsTheDefault() {
        assertEquals("builtin|Pixel 8", MicInput.pick(new int[] {MicInput.TYPE_BUILTIN_MIC}, new String[] {"Pixel 8"}));
    }

    @Test
    public void aHeadsetTakesOverFromTheBuiltInMicrophone() {
        int[] types = {MicInput.TYPE_BUILTIN_MIC, MicInput.TYPE_WIRED_HEADSET};
        assertEquals("headset|Headset", MicInput.pick(types, new String[] {"Pixel 8", "Headset"}));
    }

    @Test
    public void aUsbMicrophoneBeatsTheBuiltInOne() {
        int[] types = {MicInput.TYPE_BUILTIN_MIC, MicInput.TYPE_USB_DEVICE};
        assertEquals("usb|Blue Yeti", MicInput.pick(types, new String[] {"Pixel 8", "Blue Yeti"}));
    }

    @Test
    public void inputsThatAreNotMicrophonesAreIgnoredAndNoInputGivesNull() {
        assertNull(MicInput.pick(new int[] {7, 18}, new String[] {"Bluetooth", "Telephony"}));
        assertNull(MicInput.pick(new int[0], new String[0]));
    }

    @Test
    public void aMissingOrBarredNameCannotBreakTheTwoParts() {
        assertEquals("builtin|", MicInput.pick(new int[] {MicInput.TYPE_BUILTIN_MIC}, new String[] {null}));
        assertEquals("usb|A B", MicInput.pick(new int[] {MicInput.TYPE_USB_HEADSET}, new String[] {"A|B"}));
        assertEquals("builtin|", MicInput.pick(new int[] {MicInput.TYPE_BUILTIN_MIC}, null));
    }
}
