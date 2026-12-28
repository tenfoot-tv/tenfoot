package tv.tenfoot.remote;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Bitmap;
import android.graphics.Insets;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.net.http.SslCertificate;
import android.net.http.SslError;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.SslErrorHandler;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.io.IOException;
import java.net.URI;
import java.util.Locale;
import java.util.concurrent.CompletableFuture;

/**
 * The TV's own remote page, with what a browser does not give it: aiming by
 * turning the phone, the phone's volume keys, and connecting by itself to a TV
 * that allowed this phone once ({@link Door}). A page opened with a code is not
 * encrypted and may be changed on its way: whatever decides which TV this phone
 * trusts is asked in the app's own windows, never by the page.
 */
public final class MainActivity extends Activity implements SensorEventListener {
    private static final String START = "file:///android_asset/start.html";

    private final Aim aim = new Aim();
    private WebView web;
    private SensorManager sensors;
    /** The page shown, or null on the start screen. */
    private volatile String page;
    private boolean aiming;
    private boolean inFront;
    /** The TV this phone connects to by itself, or null. */
    private volatile Door.Known known;
    /** Looks for that TV; one at a time. */
    private Thread search;
    private boolean pairing;
    /** The start screen was asked for a code: the known TV is not looked for, and kept until another is paired. */
    private volatile boolean another;
    /** The window that asks something, and who waits for its answer. */
    private AlertDialog asking;

    @Override
    @SuppressLint("SetJavaScriptEnabled") // The page is Tenfoot's own: Tv allows home addresses only.
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        sensors = getSystemService(SensorManager.class);
        web = new WebView(this);
        web.setBackgroundColor(getColor(R.color.background));
        web.getSettings().setJavaScriptEnabled(true);
        web.getSettings().setDomStorageEnabled(true); // the page keeps the pointer's speed
        web.addJavascriptInterface(new Phone(), "TenfootPhone");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                String to = Tv.page(request.getUrl().toString());
                if (to != null) open(to);
                return true;
            }

            /** Only a TV's page is shown, however the page before it tried to go elsewhere. */
            @Override
            public void onPageStarted(WebView view, String url, Bitmap icon) {
                if (!url.equals(START) && !Tv.ours(url)) open(null);
            }

            /** The TV's certificate is its own: only the one seen while pairing is right. */
            @Override
            @SuppressLint("WebViewClientOnReceivedSslError") // Compared with the paired TV's below.
            public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
                Door.Known tv = known;
                byte[] seen = SslCertificate.saveState(error.getCertificate()).getByteArray("x509-certificate");
                boolean right = tv != null && seen != null && Door.hex(Door.hash(seen)).equals(tv.fingerprint());
                if (right) handler.proceed();
                else handler.cancel();
            }
        });
        FrameLayout frame = new FrameLayout(this);
        frame.addView(web);
        frame.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets edge = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(edge.left, edge.top, edge.right, edge.bottom);
                return WindowInsets.CONSUMED;
            }
            return view.onApplyWindowInsets(insets);
        });
        setContentView(frame);
        known = remembered();
        String last = saved == null ? null : Tv.page(saved.getString("page"));
        open(last != null ? last : saved == null ? Tv.page(getIntent().getDataString()) : null);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String to = Tv.page(intent.getDataString());
        if (to != null) open(to);
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("page", page);
    }

    private SharedPreferences store() {
        return getSharedPreferences("tv", MODE_PRIVATE);
    }

    private Door.Known remembered() {
        SharedPreferences s = store();
        String key = s.getString("key", null);
        if (key == null) return null;
        return new Door.Known(s.getString("name", "TV"), s.getString("ip", ""), s.getInt("port", Door.FIRST), key,
                s.getString("fingerprint", ""));
    }

    private void remember(Door.Known tv) {
        known = tv;
        SharedPreferences.Editor to = store().edit().clear();
        if (tv != null) {
            to.putString("name", tv.name()).putString("ip", tv.ip()).putInt("port", tv.port())
                    .putString("key", tv.key()).putString("fingerprint", tv.fingerprint());
        }
        to.apply();
    }

    /** The page of the TV this phone knows is open, not one opened with a code. */
    private boolean byItself() {
        return page != null && page.startsWith("https:");
    }

    /** Looks for the known TV until it answers, while it is what the screen waits for. */
    private void seek() {
        if (known == null || another || !inFront || search != null || page != null && !byItself()) return;
        Door.Known tv = known;
        search = new Thread(() -> {
            try {
                while (true) {
                    Door.Known here = Door.find(tv);
                    if (here != null) {
                        runOnUiThread(() -> found(tv, here));
                        return;
                    }
                    script("missing()");
                    Thread.sleep(4000);
                }
            } catch (InterruptedException stopped) {
                // Another page was opened, or the app is no longer in front.
            }
        }, "find-tv");
        search.start();
    }

    private void stopSearch() {
        if (search != null) search.interrupt();
        search = null;
    }

    private void found(Door.Known asked, Door.Known here) {
        // An answer that comes after the search was stopped, or for another TV, is not used.
        if (search == null || known != asked) return;
        search = null;
        if (here.key().isEmpty()) {
            remember(null);
            open(null);
            return;
        }
        boolean moved = !here.page().equals(page);
        remember(here);
        if (moved) open(here.page());
    }

    /** Runs a function of the page, if it has it. */
    private void script(String call) {
        String name = call.substring(0, call.indexOf('('));
        runOnUiThread(() -> web.evaluateJavascript("if(window." + name + ")" + call, null));
    }

    /** Asks in a window of the app's own and waits; false when it is closed. Never on the main thread. */
    private boolean ask(int title, String words, String digits, int yes, int no) {
        CompletableFuture<Boolean> answer = new CompletableFuture<>();
        runOnUiThread(() -> {
            if (isDestroyed()) {
                answer.complete(false);
                return;
            }
            AlertDialog.Builder window = new AlertDialog.Builder(this).setTitle(title).setMessage(words)
                    .setPositiveButton(yes, (d, which) -> answer.complete(true))
                    .setOnDismissListener(d -> answer.complete(false));
            if (no != 0) window.setNegativeButton(no, null);
            if (digits != null) {
                TextView number = new TextView(this, null, 0, R.style.Number);
                number.setGravity(Gravity.CENTER);
                number.setText(digits);
                number.setContentDescription(String.join(" ", digits.replace(" ", "").split("")));
                window.setView(number);
            }
            asking = window.create();
            asking.setCanceledOnTouchOutside(false);
            asking.show();
        });
        return answer.join();
    }

    /**
     * Asks the TV whose page is open to let this phone in from now on. The TV
     * is kept only once this phone's owner said that it shows the same number:
     * anything on the way could have answered in its place.
     */
    private void pair(int port) {
        String from = page;
        if (pairing || from == null || byItself() || port < Door.FIRST || port > Door.LAST) return;
        pairing = true;
        URI at = URI.create(from);
        new Thread(() -> {
            Door.Known old = known;
            String words = getString(R.string.pair_how);
            if (old != null) words += "\n\n" + getString(R.string.pair_replaces, old.name());
            if (!ask(R.string.pair_title, words, null, R.string.pair_yes, R.string.not_now)) {
                runOnUiThread(() -> pairing = false);
                return;
            }
            Door.Known tv = null;
            int[] why = {R.string.refused_title, R.string.refused_how};
            try {
                tv = Door.pair(at.getHost(), port, at.getPath().substring(1), Build.MODEL, digits -> {
                    boolean same = ask(R.string.same_title, getString(R.string.same_how), digits,
                            R.string.same_yes, R.string.same_no);
                    if (!same) {
                        why[0] = R.string.different_title;
                        why[1] = R.string.different_how;
                    }
                    return same;
                });
            } catch (IOException e) {
                why[0] = R.string.lost_title;
                why[1] = R.string.lost_how;
            }
            Door.Known now = tv;
            if (now == null) ask(why[0], getString(why[1]), null, R.string.close, 0);
            runOnUiThread(() -> {
                pairing = false;
                if (now == null) return;
                another = false;
                remember(now);
                // Not over another TV's page, opened while this one was asking.
                if (from.equals(page)) open(now.page());
            });
        }, "pair").start();
    }

    /** Opens a TV's page, or the start screen for null. */
    private void open(String to) {
        page = to;
        stopSearch();
        aim(false);
        web.loadUrl(to == null ? START : to);
        if (to == null) seek();
        else if (!byItself()) forgotten(to);
    }

    /**
     * A page opened with a code offers to connect by itself only while no TV is known.
     * If this is the known TV and it has forgotten this phone, the phone forgets it too.
     * The TV itself says so, over the encrypted connection; the page can't.
     */
    private void forgotten(String at) {
        Door.Known tv = known;
        if (tv == null) return;
        String ip = URI.create(at).getHost();
        new Thread(() -> {
            if (!Door.forgot(tv, ip)) return;
            runOnUiThread(() -> {
                if (known == tv) remember(null);
            });
        }, "still-known").start();
    }

    @Override
    protected void onResume() {
        super.onResume();
        inFront = true;
        web.onResume();
        aim(aiming);
        if (page == null) seek();
    }

    @Override
    protected void onPause() {
        inFront = false;
        stopSearch();
        sensors.unregisterListener(this);
        web.onPause();
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        if (asking != null) asking.dismiss(); // whoever waits for it gets a no
        web.destroy();
        super.onDestroy();
    }

    /** The phone's volume keys are the TV's while a TV's page is open. */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        String key = switch (event.getKeyCode()) {
            case KeyEvent.KEYCODE_VOLUME_UP -> "louder";
            case KeyEvent.KEYCODE_VOLUME_DOWN -> "quieter";
            case KeyEvent.KEYCODE_VOLUME_MUTE -> "mute";
            default -> null;
        };
        if (key == null || page == null) return super.dispatchKeyEvent(event);
        boolean again = event.getRepeatCount() > 0;
        if (event.getAction() == KeyEvent.ACTION_DOWN && !(again && key.equals("mute"))) {
            web.evaluateJavascript("press('" + key + "')", null);
        }
        return true;
    }

    private void aim(boolean on) {
        aiming = on;
        sensors.unregisterListener(this);
        if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (!on || !inFront) return;
        aim.restart();
        sensors.registerListener(this, gyroscope(), SensorManager.SENSOR_DELAY_GAME);
        Sensor down = sensors.getDefaultSensor(Sensor.TYPE_GRAVITY);
        if (down == null) down = sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER);
        sensors.registerListener(this, down, SensorManager.SENSOR_DELAY_UI);
    }

    private Sensor gyroscope() {
        return sensors.getDefaultSensor(Sensor.TYPE_GYROSCOPE);
    }

    @Override
    public void onSensorChanged(SensorEvent e) {
        if (e.sensor.getType() != Sensor.TYPE_GYROSCOPE) {
            aim.gravity(e.values[0], e.values[1], e.values[2]);
            return;
        }
        float[] by = aim.turned(e.values[0], e.values[1], e.values[2], e.timestamp);
        if (by != null) web.evaluateJavascript(String.format(Locale.ROOT, "tilt(%.2f,%.2f)", by[0], by[1]), null);
    }

    @Override
    public void onAccuracyChanged(Sensor sensor, int accuracy) {}

    /**
     * What the pages may ask of the phone. Any page can call these, also one
     * that was changed on its way here, so none of them trusts or forgets a TV
     * by itself.
     */
    private final class Phone {
        /** Whether this phone can feel itself turn. */
        @JavascriptInterface
        public boolean canAim() {
            return gyroscope() != null;
        }

        @JavascriptInterface
        public void aim(boolean on) {
            runOnUiThread(() -> MainActivity.this.aim(on && page != null));
        }

        /** The start screen: a typed address. False when it is not a TV's. */
        @JavascriptInterface
        public boolean connect(String typed) {
            String to = page == null ? Tv.page(typed) : null;
            if (to != null) runOnUiThread(() -> open(to));
            return to != null;
        }

        /**
         * Back to the start screen, once the page has disconnected. A paired TV
         * is forgotten when its own page asks: only that one has the key in its address.
         */
        @JavascriptInterface
        public void leave(String base) {
            runOnUiThread(() -> {
                if (known != null && ("/" + known.key()).equals(base)) remember(null);
                open(null);
            });
        }

        /** The start screen: the name of the TV this phone connects to by itself, or nothing. */
        @JavascriptInterface
        public String known() {
            Door.Known tv = known;
            return tv == null || another || page != null ? "" : tv.name();
        }

        /** Whether this phone connects to a TV by itself, so that a page need not offer it. */
        @JavascriptInterface
        public boolean paired() {
            return known != null && !another;
        }

        /** The start screen: use a code instead. The known TV is kept until another is paired. */
        @JavascriptInterface
        public void another() {
            runOnUiThread(() -> {
                if (page != null) return;
                another = true;
                stopSearch();
            });
        }

        /** Connect by itself from now on: the app asks its owner, then the TV. */
        @JavascriptInterface
        public void pair(int port) {
            runOnUiThread(() -> MainActivity.this.pair(port));
        }

        /** The page lost its TV: it may have a new address. */
        @JavascriptInterface
        public void lost() {
            runOnUiThread(() -> {
                if (byItself()) seek();
            });
        }
    }
}
