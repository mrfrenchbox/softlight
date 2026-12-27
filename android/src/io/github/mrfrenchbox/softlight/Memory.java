package io.github.mrfrenchbox.softlight;

import android.content.SharedPreferences;
import android.webkit.JavascriptInterface;

/**
 * What softlight's page keeps on this phone (its pairing), under the
 * computer's name: a browser keeps it by address, and forgets the pairing
 * when the address changes. Same three calls as the browser's localStorage
 * (page/remote.js). Called by the page's thread.
 */
final class Memory {
    /** The page's object. */
    static final String NAME = "SoftlightApp";

    private final SharedPreferences kept;
    private volatile String computer = "";

    Memory(SharedPreferences kept) {
        this.kept = kept;
    }

    void of(String computer) {
        this.computer = computer;
    }

    @JavascriptInterface
    public String getItem(String key) {
        return kept.getString(place(key), null);
    }

    @JavascriptInterface
    public void setItem(String key, String value) {
        kept.edit().putString(place(key), value).apply();
    }

    @JavascriptInterface
    public void removeItem(String key) {
        kept.edit().remove(place(key)).apply();
    }

    private String place(String key) {
        return "page/" + key + "/" + computer;
    }
}
