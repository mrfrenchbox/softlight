package io.github.mrfrenchbox.softlight;

import android.content.Context;
import android.net.nsd.NsdManager;
import android.net.nsd.NsdServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.Looper;

import java.net.Inet4Address;
import java.util.ArrayDeque;

/**
 * Listens on the Wi-Fi for the softlights that announce themselves
 * (crates/sl-remote/src/announce.rs), from start() to stop(). Everything
 * runs and is told on the main thread. Used once: a new one per search.
 */
@SuppressWarnings("deprecation") // resolveService: its successor needs Android 14.
final class Finder implements NsdManager.DiscoveryListener {
    interface Told {
        void found(String name, Place place);

        void gone(String name);

        void failed();
    }

    private static final String SERVICE = "_softlight._tcp";
    private static final int TRIES = 3;
    private static final long TRY_AGAIN_MS = 500;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final NsdManager nsd;
    private final WifiManager.MulticastLock lock;
    private final Told told;
    /** Android before 14 asks for one address at a time. */
    private final ArrayDeque<NsdServiceInfo> waiting = new ArrayDeque<>();
    private boolean asking;
    private boolean stopped;

    Finder(Context context, Told told) {
        this.told = told;
        nsd = (NsdManager) context.getSystemService(Context.NSD_SERVICE);
        WifiManager wifi = (WifiManager) context.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        // Some phones drop these messages without it.
        lock = wifi.createMulticastLock("softlight");
        lock.setReferenceCounted(false);
    }

    void start() {
        lock.acquire();
        nsd.discoverServices(SERVICE, NsdManager.PROTOCOL_DNS_SD, this);
    }

    void stop() {
        stopped = true;
        waiting.clear();
        lock.release();
        try {
            nsd.stopServiceDiscovery(this);
        } catch (IllegalArgumentException notStarted) {
            // The search had failed: nothing to stop.
        }
    }

    private void ask() {
        if (stopped || asking || waiting.isEmpty()) return;
        asking = true;
        ask(waiting.poll(), TRIES);
    }

    private void ask(NsdServiceInfo service, int tries) {
        nsd.resolveService(service, new NsdManager.ResolveListener() {
            @Override
            public void onServiceResolved(NsdServiceInfo info) {
                main.post(() -> {
                    Place place = info.getHost() instanceof Inet4Address ? Place.read(info.getHost().getHostAddress() + ":" + info.getPort()) : null;
                    if (!stopped && place != null) told.found(service.getServiceName(), place);
                    next();
                });
            }

            @Override
            public void onResolveFailed(NsdServiceInfo info, int error) {
                main.postDelayed(() -> {
                    if (!stopped && tries > 1) ask(service, tries - 1);
                    else next();
                }, TRY_AGAIN_MS);
            }
        });
    }

    private void next() {
        asking = false;
        ask();
    }

    @Override
    public void onServiceFound(NsdServiceInfo service) {
        main.post(() -> {
            waiting.add(service);
            ask();
        });
    }

    @Override
    public void onServiceLost(NsdServiceInfo service) {
        main.post(() -> {
            if (!stopped) told.gone(service.getServiceName());
        });
    }

    @Override
    public void onStartDiscoveryFailed(String type, int error) {
        main.post(() -> {
            if (!stopped) told.failed();
        });
    }

    @Override
    public void onStopDiscoveryFailed(String type, int error) {}

    @Override
    public void onDiscoveryStarted(String type) {}

    @Override
    public void onDiscoveryStopped(String type) {}
}
