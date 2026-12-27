package io.github.mrfrenchbox.softlight;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.Map;
import java.util.TreeMap;

/**
 * The phone app: finds the softlights of the Wi-Fi (Finder), then shows the
 * remote softlight itself serves (crates/sl-remote/page), full screen, the
 * phone kept awake. The remote's buttons are all in that page: nothing of
 * the show is known here.
 *
 * The computer played last opens by itself, and is followed to its new
 * address when it changes. « Back » returns to the list.
 */
public final class MainActivity extends Activity implements Finder.Told {
    private static final String LAST = "last";
    private static final int PAD_DP = 24;

    private final Map<String, Place> found = new TreeMap<>();
    private SharedPreferences kept;
    private Memory memory;
    private Finder finder;
    private WebView page;
    private View choice;
    private LinearLayout computers;
    private TextView state;
    /** The computer whose page is open, and where; null: the list is shown. */
    private String open;
    private Place at;
    /** The user came back to the list: nothing opens by itself. */
    private boolean choosing;

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        kept = getSharedPreferences("softlight", MODE_PRIVATE);
        memory = new Memory(kept);
        FrameLayout root = new FrameLayout(this);
        page = makePage();
        choice = makeChoice();
        root.addView(page);
        root.addView(choice);
        setContentView(root);
        showList(null);
    }

    @Override
    protected void onStart() {
        super.onStart();
        page.onResume();
        found.clear();
        list();
        finder = new Finder(this, this);
        finder.start();
    }

    @Override
    protected void onStop() {
        finder.stop();
        // The page sees itself hidden and lets go of what it held.
        page.onPause();
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        page.destroy();
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation") // Its successor needs Android 13.
    public void onBackPressed() {
        if (open == null) {
            super.onBackPressed();
            return;
        }
        choosing = true;
        showList(null);
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) fullScreen(open != null);
    }

    // ---- What the search says ----

    @Override
    public void found(String name, Place place) {
        found.put(name, place);
        list();
        boolean moved = name.equals(open) && !place.origin.equals(at.origin);
        boolean last = open == null && !choosing && name.equals(kept.getString(LAST, null));
        if (moved || last) show(name, place);
    }

    @Override
    public void gone(String name) {
        // An open page stays: it says itself that softlight is silent, and
        // comes back by itself.
        found.remove(name);
        list();
    }

    @Override
    public void failed() {
        state.setText("La recherche ne marche pas sur ce téléphone. Tape l'adresse affichée par softlight.");
    }

    // ---- The two screens ----

    private void show(String name, Place place) {
        open = name;
        at = place;
        choosing = false;
        memory.of(name);
        kept.edit().putString(LAST, name).apply();
        page.loadUrl(place.origin + "/");
        choice.setVisibility(View.GONE);
        page.setVisibility(View.VISIBLE);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        fullScreen(true);
    }

    private void showList(String why) {
        open = null;
        at = null;
        // Closes the line: softlight sees the phone go.
        page.loadUrl("about:blank");
        page.setVisibility(View.GONE);
        choice.setVisibility(View.VISIBLE);
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        fullScreen(false);
        list();
        if (why != null) state.setText(why);
    }

    private void list() {
        computers.removeAllViews();
        for (Map.Entry<String, Place> one : found.entrySet()) {
            Button button = new Button(this);
            button.setAllCaps(false);
            button.setText(one.getKey());
            button.setOnClickListener(v -> show(one.getKey(), one.getValue()));
            computers.addView(button);
        }
        state.setText(found.isEmpty()
            ? "Recherche de softlight sur le Wi-Fi…\n\nSur l'ordinateur : menu ☰, « Télécommande sur téléphone… », coche « Télécommande allumée »."
            : "Choisis l'ordinateur :");
    }

    private View makeChoice() {
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setGravity(Gravity.CENTER_VERTICAL);
        int pad = Math.round(PAD_DP * getResources().getDisplayMetrics().density);
        column.setPadding(pad, pad * 2, pad, pad * 2);
        TextView title = new TextView(this);
        title.setText("softlight");
        title.setTextSize(28);
        state = new TextView(this);
        state.setTextSize(16);
        state.setPadding(0, pad, 0, pad);
        computers = new LinearLayout(this);
        computers.setOrientation(LinearLayout.VERTICAL);
        EditText address = new EditText(this);
        address.setHint("Ou l'adresse : 192.168.1.20:8765");
        address.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        address.setImeOptions(EditorInfo.IME_ACTION_GO);
        address.setSingleLine(true);
        address.setOnEditorActionListener((view, action, event) -> {
            Place place = Place.read(address.getText().toString());
            if (place == null) address.setError("Pas une adresse du réseau local");
            else show(place.origin, place);
            return true;
        });
        column.addView(title);
        column.addView(state);
        column.addView(computers);
        column.addView(address);
        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.addView(column);
        return scroll;
    }

    @SuppressLint("SetJavaScriptEnabled") // Only softlight's page is ever opened.
    private WebView makePage() {
        WebView view = new WebView(this);
        view.setBackgroundColor(Color.TRANSPARENT);
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.getSettings().setAllowContentAccess(false);
        view.addJavascriptInterface(memory, Memory.NAME);
        view.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest request) {
                return at == null || !at.holds(request.getUrl().toString());
            }

            @Override
            public void onReceivedError(WebView v, WebResourceRequest request, WebResourceError error) {
                if (open != null && request.isForMainFrame() && at.holds(request.getUrl().toString())) {
                    showList("« " + open + " » ne répond pas. Vérifie que le téléphone est sur le même Wi-Fi et que la télécommande est allumée.");
                }
            }
        });
        return view;
    }

    @SuppressWarnings("deprecation") // Before Android 11.
    private void fullScreen(boolean on) {
        View root = getWindow().getDecorView();
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            root.setSystemUiVisibility(on ? View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION : 0);
            return;
        }
        WindowInsetsController bars = root.getWindowInsetsController();
        if (bars == null) return;
        if (on) {
            bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            bars.hide(WindowInsets.Type.systemBars());
        } else {
            bars.show(WindowInsets.Type.systemBars());
        }
    }
}
