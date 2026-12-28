package tv.tenfoot.remote;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class TvTest {
    @Test
    public void onlyATvOnAHomeNetworkOpens() {
        String page = "http://192.168.1.20:49155/0341";
        for (String typed : new String[] {page, "tenfoot://192.168.1.20:49155/0341", " 192.168.1.20:49155/0341/ "}) {
            assertEquals(typed, page, Tv.page(typed));
        }
        assertEquals("http://172.16.0.2:80/0000", Tv.page("172.16.0.2:80/0000"));
        for (String wrong : new String[] {
            null, "", "192.168.1.20", "192.168.1.20:49155", "8.8.8.8:80/0341", "172.32.0.1:80/0341",
            "192.168.1.300:80/0341", "192.168.1.20:70000/0341", "192.168.1.20:80/0341/state",
            "https://192.168.1.20:80/0341", "tenfoot://example.com/0341", "javascript:alert(1)",
            "http://192.168.1.20:80@example.com/0341"
        }) {
            assertNull(wrong, Tv.page(wrong));
        }
    }

    @Test
    public void onlyATvsPageIsShown() {
        String paired = "https://192.168.1.20:47811/" + "0a".repeat(32);
        assertTrue(Tv.ours(paired));
        assertTrue(Tv.ours("http://192.168.1.20:49155/0341"));
        for (String other : new String[] {
            "https://8.8.8.8:47811/" + "0a".repeat(32), paired.replace("47811", "443"), paired + "/state",
            paired.replace("https", "http"), "https://example.com/", "http://example.com/0341", "about:blank",
            "https://192.168.1.20:47811/0341"
        }) {
            assertFalse(other, Tv.ours(other));
        }
    }
}
