package tv.tenfoot.remote;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Intent;
import android.graphics.Insets;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.os.Build;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import java.util.Locale;

/**
 * The TV's own remote page, with what a browser keeps from a page that is not
 * encrypted: aiming by turning the phone, and the phone's volume keys.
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
        String last = saved == null ? null : saved.getString("page");
        if (last != null) open(Tv.page(last));
        else open(Tv.page(getIntent().getDataString()));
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

    /** Opens a TV's page, or the start screen for null. */
    private void open(String to) {
        page = to;
        aim(false);
        web.loadUrl(to == null ? START : to);
    }

    @Override
    protected void onResume() {
        super.onResume();
        inFront = true;
        web.onResume();
        aim(aiming);
    }

    @Override
    protected void onPause() {
        inFront = false;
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

        /** Back to the start screen, once the page has disconnected. */
        @JavascriptInterface
        public void leave() {
            runOnUiThread(() -> open(null));
        }
    }
}
