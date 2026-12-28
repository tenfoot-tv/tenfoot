package tv.tenfoot.remote;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** The address of a TV's remote page: a private network address, a port and the code. */
final class Tv {
    private static final Pattern ADDRESS = Pattern.compile(
            "\\s*(?:(?:http|tenfoot)://)?(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3}):(\\d{1,5})/(\\d{4})/?\\s*");

    /** The page of a paired TV: encrypted, on one of its ports, with this phone's key. */
    private static final Pattern PAIRED = Pattern.compile("https://([0-9.]+:4781[1-5])/[0-9a-f]{64}");

    private Tv() {}

    /** Whether this is the address of a TV's page, with digits or with a key. */
    static boolean ours(String url) {
        Matcher m = PAIRED.matcher(url);
        return url.equals(page(url)) || m.matches() && page(m.group(1) + "/0000") != null;
    }

    /** The page's full address, or null for anything that is not a TV on a home network. */
    static String page(String typed) {
        Matcher m = typed == null ? null : ADDRESS.matcher(typed);
        if (m == null || !m.matches()) return null;
        int[] ip = new int[4];
        for (int i = 0; i < 4; i++) {
            ip[i] = Integer.parseInt(m.group(i + 1));
            if (ip[i] > 255) return null;
        }
        int port = Integer.parseInt(m.group(5));
        boolean home = ip[0] == 10 || ip[0] == 172 && ip[1] >= 16 && ip[1] <= 31 || ip[0] == 192 && ip[1] == 168;
        if (!home || port < 1 || port > 65535) return null;
        return "http://" + ip[0] + "." + ip[1] + "." + ip[2] + "." + ip[3] + ":" + port + "/" + m.group(6);
    }
}
