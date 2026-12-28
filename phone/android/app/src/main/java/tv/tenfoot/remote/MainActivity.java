package tv.tenfoot.remote;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Insets;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.net.http.SslCertificate;
import android.net.http.SslError;
import android.os.Build;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.SslErrorHandler;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.io.IOException;
import java.net.URI;
import java.util.Locale;

/**
 * The TV's own remote page, with what a browser does not give it: aiming by
 * turning the phone, the phone's volume keys, and connecting by itself to a TV
 * that allowed this phone once ({@link Door}).
 */
public final class MainActivity extends Activity implements SensorEventListener {
    private static final String START = "file:///android_asset/start.html";

    private final Aim aim = new Aim();
    private WebView web;
    private SensorManager sensors;
    /** The page shown, or null on the start screen. */
    private String page;
    private boolean aiming;
    private boolean inFront;
    /** The TV this phone connects to by itself, or null. */
    private volatile Door.Known known;
    /** Looks for that TV; one at a time. */
    private Thread search;
    private boolean pairing;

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
        if (known == null || !inFront || search != null || page != null && !byItself()) return;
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

    /** Asks the TV whose page is open to let this phone in from now on. */
    private void pair(int port) {
        String from = page;
        if (pairing || from == null || byItself() || port < Door.FIRST || port > Door.LAST) return;
        pairing = true;
        URI at = URI.create(from);
        new Thread(() -> {
            Door.Known tv = null;
            String how = "no";
            try {
                tv = Door.pair(at.getHost(), port, at.getPath().substring(1), Build.MODEL,
                        digits -> script("pairing('ask','" + digits + "')"));
            } catch (IOException e) {
                how = "lost";
            }
            Door.Known now = tv;
            String said = "pairing('" + how + "')";
            runOnUiThread(() -> {
                pairing = false;
                if (now == null) {
                    script(said);
                    return;
                }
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

    /** What the pages may ask of the phone. */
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
            String to = Tv.page(typed);
            if (to != null) runOnUiThread(() -> open(to));
            return to != null;
        }

        /** Back to the start screen, once the page has disconnected: a paired TV is forgotten. */
        @JavascriptInterface
        public void leave() {
            runOnUiThread(() -> {
                if (byItself()) remember(null);
                open(null);
            });
        }

        /** The name of the TV this phone connects to by itself, or nothing. */
        @JavascriptInterface
        public String known() {
            Door.Known tv = known;
            return tv == null ? "" : tv.name();
        }

        /** The start screen: use a code instead. */
        @JavascriptInterface
        public void forget() {
            runOnUiThread(() -> {
                if (page != null) return;
                stopSearch();
                remember(null);
            });
        }

        /** Connect by itself from now on; the TV asks first. The page hears of it in pairing(). */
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
