package tv.tenfoot.remote;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertThrows;
import static org.junit.Assert.assertTrue;

import java.io.IOException;
import java.net.InetSocketAddress;
import java.util.Arrays;
import java.util.List;
import org.junit.Assume;
import org.junit.Test;

public class DoorTest {
    private static byte[] all(int value) {
        byte[] bytes = new byte[32];
        Arrays.fill(bytes, (byte) value);
        return bytes;
    }

    /** The same numbers as in phone_door.rs. */
    @Test
    public void bothScreensShowTheSameDigits() {
        assertEquals("158 368", Door.digits(all(1), all(2), all(3)));
    }

    @Test
    public void aKeyIsReadWholeOrNotAtAll() throws IOException {
        assertEquals("0a".repeat(32), Door.hex(Door.unhex("0a".repeat(32))));
        for (String wrong : new String[] {"", "0a", "zz".repeat(32), "0A".repeat(32), "0a".repeat(33)}) {
            assertThrows(IOException.class, () -> Door.unhex(wrong));
        }
    }

    @Test
    public void theLastAddressComesFirstAndOnlyTheOwnNetworkIsSearched() {
        Door.Known tv = new Door.Known("Den", "192.168.1.20", 47811, "k", "f");
        List<InetSocketAddress> places = Door.places(tv, List.of("192.168.1.7"));
        assertEquals("192.168.1.20", places.get(0).getHostString());
        assertEquals(5 + 252, places.size());
        for (InetSocketAddress at : places) assertEquals(at.toString(), true, at.getHostString().startsWith("192.168.1."));
        assertFalse(places.contains(InetSocketAddress.createUnresolved("192.168.1.7", 47811)));
        assertEquals("only the last address without Wi-Fi", 5, Door.places(tv, List.of()).size());
    }

    /**
     * Against Tenfoot's own server: `cargo test -p launcherd --lib a_phone_in_java -- --ignored`
     * says how. Skipped otherwise.
     */
    @Test
    public void pairsWithTheRealServer() throws Exception {
        String port = System.getenv("TENFOOT_DOOR");
        Assume.assumeNotNull(port);
        int at = Integer.parseInt(port);
        String[] shown = new String[1];
        Door.Known tv = Door.pair("127.0.0.1", at, "0341", "Java phone", number -> {
            shown[0] = number;
            return true;
        });
        assertNotNull(tv);
        assertEquals(7, shown[0].length());
        System.out.println("DIGITS " + shown[0]);
        assertEquals(Door.Answer.YES, Door.ask(tv, "127.0.0.1", at, 1000));
        Door.Known stranger = new Door.Known("x", tv.ip(), at, "0".repeat(64), tv.fingerprint());
        assertEquals(Door.Answer.FORGOTTEN, Door.ask(stranger, "127.0.0.1", at, 1000));
        assertTrue("a new scan may ask again", Door.forgot(stranger, "127.0.0.1"));
        assertFalse("still known", Door.forgot(tv, "127.0.0.1"));
        Door.Known impostor = new Door.Known("x", tv.ip(), at, tv.key(), "0".repeat(64));
        assertEquals("the key stays here", Door.Answer.NO, Door.ask(impostor, "127.0.0.1", at, 1000));
        assertFalse("another TV says nothing about this one", Door.forgot(impostor, "127.0.0.1"));
    }
}
