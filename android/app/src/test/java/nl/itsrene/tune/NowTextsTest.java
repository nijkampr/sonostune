package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertTrue;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Paths;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import org.junit.Test;

public class NowTextsTest {
    private static String string(String xml, String name) {
        Matcher m = Pattern.compile("<string name=\"" + name + "\">(.*?)</string>").matcher(xml);
        assertTrue(name + " is in strings.xml", m.find());
        return m.group(1).replace("\\'", "'");
    }

    @Test
    public void theTestWordsAreTheWordsInStringsXml() throws Exception {
        String xml = new String(Files.readAllBytes(Paths.get("src/main/res/values/strings.xml")), StandardCharsets.UTF_8);
        NowTexts e = NowTexts.ENGLISH;
        assertEquals(string(xml, "widget_asking"), e.asking);
        assertEquals(string(xml, "now_no_address_title"), e.noAddressTitle);
        assertEquals(string(xml, "now_no_address_text"), e.noAddressText);
        assertEquals(string(xml, "now_no_network_title"), e.noNetworkTitle);
        assertEquals(string(xml, "now_no_network_text"), e.noNetworkText);
        assertEquals(string(xml, "now_unreadable_title"), e.unreadableTitle);
        assertEquals(string(xml, "now_unreadable_text"), e.unreadableText);
        assertEquals(string(xml, "now_timed_out_title"), e.timedOutTitle);
        assertEquals(string(xml, "now_timed_out_text"), e.timedOutText);
        assertEquals(string(xml, "now_error_fallback"), e.errorFallback);
        assertEquals(string(xml, "now_error_todo_fallback"), e.errorTodoFallback);
        assertEquals(string(xml, "now_done"), e.done);
        assertEquals(string(xml, "now_nothing"), e.nothing);
        assertEquals(string(xml, "app_name"), e.appName);
    }

    @Test
    public void noAddressNeverAsksToTypeOne() {
        assertTrue(!NowTexts.ENGLISH.noAddressText.contains("address"));
    }

    @Test
    public void aTimeoutCanBeTriedAgain() {
        NowStatus s = NowStatus.timedOut();
        assertTrue(s.failed);
        FavouriteStatus f = FavouriteStatus.timedOut();
        assertTrue(f.failed);
        assertTrue("a tap reads again, it does not open the app", !f.opensApp);
    }
}
