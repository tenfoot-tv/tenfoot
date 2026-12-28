package tv.tenfoot.remote;

import java.io.BufferedInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.Inet4Address;
import java.net.InetSocketAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;

/**
 * The TV's encrypted way in for phones it knows: pairing, and finding the TV
 * again when its address changed. The other side, with the pairing talk
 * explained, is crates/launcherd/src/supervisor/phone_door.rs.
 */
final class Door {
    static final int FIRST = 47811, LAST = 47815;
    private static final String HEX = "0123456789abcdef";

    /** A TV this phone is paired with. The fingerprint is its certificate's. */
    record Known(String name, String ip, int port, String key, String fingerprint) {
        String page() {
            return "https://" + ip + ":" + port + "/" + key;
        }

        Known at(String ip, int port) {
            return new Known(name, ip, port, key, fingerprint);
        }
    }

    enum Answer { YES, FORGOTTEN, NO }

    /** Asks this phone's owner whether the TV shows these digits; waits for the answer. */
    interface Compare {
        boolean same(String digits);
    }

    private Door() {}

    static String hex(byte[] bytes) {
        StringBuilder text = new StringBuilder();
        for (byte b : bytes) text.append(HEX.charAt(b >> 4 & 15)).append(HEX.charAt(b & 15));
        return text.toString();
    }

    static byte[] unhex(String text) throws IOException {
        if (!text.matches("[0-9a-f]{64}")) throw new IOException("not 32 bytes");
        byte[] bytes = new byte[32];
        for (int i = 0; i < 32; i++) bytes[i] = (byte) Integer.parseInt(text.substring(2 * i, 2 * i + 2), 16);
        return bytes;
    }

    static byte[] hash(byte[]... parts) {
        try {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            for (byte[] part : parts) sha.update(part);
            return sha.digest();
        } catch (GeneralSecurityException missing) {
            throw new IllegalStateException(missing);
        }
    }

    /** The six digits both screens show. */
    static String digits(byte[] certificate, byte[] phone, byte[] tv) {
        byte[] sum = hash("tenfoot pair 1".getBytes(StandardCharsets.US_ASCII), certificate, phone, tv);
        long number = ((sum[0] & 255L) << 24 | (sum[1] & 255L) << 16 | (sum[2] & 255L) << 8 | sum[3] & 255L) % 1_000_000;
        return String.format(Locale.ROOT, "%03d %03d", number / 1000, number % 1000);
    }

    /**
     * An encrypted connection. The certificate is the TV's own, so nobody vouches
     * for it: every caller compares the fingerprint before it says anything secret.
     */
    private static SSLSocket open(String ip, int port, int patience) throws IOException {
        TrustManager any = new X509TrustManager() {
            @Override
            public void checkClientTrusted(X509Certificate[] chain, String type) throws CertificateException {
                throw new CertificateException();
            }

            @Override
            public void checkServerTrusted(X509Certificate[] chain, String type) {}

            @Override
            public X509Certificate[] getAcceptedIssuers() {
                return new X509Certificate[0];
            }
        };
        Socket tcp = new Socket();
        try {
            tcp.connect(new InetSocketAddress(ip, port), patience);
            tcp.setSoTimeout(3000);
            tcp.setTcpNoDelay(true);
            SSLContext tls = SSLContext.getInstance("TLS");
            tls.init(null, new TrustManager[] {any}, null);
            SSLSocket sealed = (SSLSocket) tls.getSocketFactory().createSocket(tcp, ip, port, true);
            sealed.startHandshake();
            return sealed;
        } catch (GeneralSecurityException | IOException e) {
            tcp.close();
            throw e instanceof IOException io ? io : new IOException(e);
        }
    }

    private static byte[] fingerprint(SSLSocket sealed) throws IOException {
        try {
            return hash(sealed.getSession().getPeerCertificates()[0].getEncoded());
        } catch (CertificateException e) {
            throw new IOException(e);
        }
    }

    private static String line(InputStream in) throws IOException {
        StringBuilder text = new StringBuilder();
        for (int c = in.read(); c != '\n'; c = in.read()) {
            if (c < 0 || text.length() > 300) throw new IOException("the TV hung up");
            text.append((char) c);
        }
        return text.toString().trim();
    }

    private static void say(SSLSocket sealed, String text) throws IOException {
        sealed.getOutputStream().write((text + "\n").getBytes(StandardCharsets.UTF_8));
        sealed.getOutputStream().flush();
    }

    /** Pairs with the TV at this address. Null when it, or this phone's owner, said no. */
    static Known pair(String ip, int port, String code, String phone, Compare compare) throws IOException {
        try (SSLSocket sealed = open(ip, port, 2000)) {
            byte[] certificate = fingerprint(sealed);
            InputStream in = new BufferedInputStream(sealed.getInputStream());
            say(sealed, "PAIR 1 " + code + " " + phone.replace('\n', ' '));
            String promise = line(in);
            if (promise.equals("CODE")) return null;
            byte[] mine = new byte[32];
            new SecureRandom().nextBytes(mine);
            say(sealed, hex(mine));
            byte[] tv = unhex(line(in));
            if (!hex(hash(tv)).equals(promise)) throw new IOException("the TV changed its number");
            boolean same = compare.same(digits(certificate, mine, tv));
            say(sealed, same ? "YES" : "NO");
            if (!same) return null;
            sealed.setSoTimeout(75_000); // the TV asks for a minute
            String[] answer = line(in).split(" ", 3);
            if (!answer[0].equals("OK") || answer.length < 2) return null;
            unhex(answer[1]);
            return new Known(answer.length > 2 ? answer[2] : "TV", ip, port, answer[1], hex(certificate));
        }
    }

    /** Whether the TV this phone knows is at this address, and still knows the phone. */
    static Answer ask(Known tv, String ip, int port, int patience) {
        try (SSLSocket sealed = open(ip, port, patience)) {
            // The key goes to this one certificate only.
            if (!hex(fingerprint(sealed)).equals(tv.fingerprint())) return Answer.NO;
            say(sealed, "GET /" + tv.key() + "/state HTTP/1.1\r\nHost: " + ip + ":" + port + "\r\n\r");
            String first = line(new BufferedInputStream(sealed.getInputStream()));
            if (first.startsWith("HTTP/1.1 200")) return Answer.YES;
            return first.startsWith("HTTP/1.1 403") ? Answer.FORGOTTEN : Answer.NO;
        } catch (IOException e) {
            return Answer.NO;
        }
    }

    /** Whether the TV at this address is the one this phone knows, and has forgotten the phone. */
    static boolean forgot(Known tv, String ip) {
        for (int port = FIRST; port <= LAST; port++) {
            Answer answer = ask(tv, ip, port, 600);
            if (answer != Answer.NO) return answer == Answer.FORGOTTEN;
        }
        return false;
    }

    /** Where to look: the last address first, then this phone's own network. */
    static List<InetSocketAddress> places(Known tv, List<String> own) {
        List<InetSocketAddress> places = new ArrayList<>();
        for (int port = FIRST; port <= LAST; port++) places.add(InetSocketAddress.createUnresolved(tv.ip(), port));
        for (String mine : own) {
            String net = mine.substring(0, mine.lastIndexOf('.') + 1);
            for (int i = 1; i < 255; i++) {
                String ip = net + i;
                if (!ip.equals(mine) && !ip.equals(tv.ip())) places.add(InetSocketAddress.createUnresolved(ip, FIRST));
            }
        }
        return places;
    }

    /** This phone's addresses on a home network: Wi-Fi or a cable, never mobile data. */
    static List<String> own() {
        List<String> own = new ArrayList<>();
        try {
            for (NetworkInterface card : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!card.getName().matches("(wlan|eth).*") || !card.isUp()) continue;
                for (InterfaceAddress a : card.getInterfaceAddresses()) {
                    if (a.getAddress() instanceof Inet4Address ip && ip.isSiteLocalAddress()) own.add(ip.getHostAddress());
                }
            }
        } catch (IOException none) {
            // No network: nothing to look through.
        }
        return own;
    }

    /** Looks for the TV once. Its address now; the same with an empty key when it forgot this phone; or null. */
    static Known find(Known tv) throws InterruptedException {
        ExecutorService many = Executors.newFixedThreadPool(32);
        try {
            List<InetSocketAddress> places = places(tv, own());
            List<Future<Answer>> answers = new ArrayList<>();
            for (InetSocketAddress at : places) {
                answers.add(many.submit(() -> ask(tv, at.getHostString(), at.getPort(), 600)));
            }
            for (int i = 0; i < places.size(); i++) {
                Answer answer;
                try {
                    answer = answers.get(i).get();
                } catch (java.util.concurrent.ExecutionException e) {
                    continue;
                }
                if (answer == Answer.NO) continue;
                Known here = tv.at(places.get(i).getHostString(), places.get(i).getPort());
                return answer == Answer.YES ? here : new Known(here.name(), here.ip(), here.port(), "", here.fingerprint());
            }
            return null;
        } finally {
            many.shutdownNow();
        }
    }
}
