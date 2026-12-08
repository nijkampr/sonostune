package nl.itsrene.tune;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

public class ProfileResultTest {
    @Test
    public void aDoneAnswerIsItsMessage() {
        assertEquals("Profile 'film' applied: 8 settings.", ProfileResult.say("{\"version\":1,\"ok\":true,\"message\":\"Profile 'film' applied: 8 settings.\"}"));
    }

    @Test
    public void anErrorIsWhatWentWrongAndWhatToDo() {
        String json = "{\"version\":1,\"error\":{\"code\":\"no_speaker\",\"message\":\"Couldn't reach Den.\",\"what_to_do\":\"Check the Wi-Fi.\"}}";
        assertEquals("Couldn't reach Den. Check the Wi-Fi.", ProfileResult.say(json));
    }

    @Test
    public void anAnswerWeCannotReadSaysToOpenTheApp() {
        for (String bad : new String[] {null, "", "not json", "{}", "{\"ok\":false}", "[1]"}) {
            assertEquals(bad, ProfileResult.UNREADABLE, ProfileResult.say(bad));
        }
    }
}
