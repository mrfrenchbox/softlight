package io.github.mrfrenchbox.softlight;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Where a softlight answers: an IPv4 address of the local network and a
 * port. Nothing else is ever opened by the app. Plain Java: tested on the
 * computer (test/).
 */
final class Place {
    /** sl_remote::DEFAULT_PORT. */
    static final int DEFAULT_PORT = 8765;

    private static final Pattern TYPED = Pattern.compile("(?:http://)?(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})(?::(\\d{1,5}))?/?");

    final String origin;

    private Place(String origin) {
        this.origin = origin;
    }

    /** The place an address leads to; null when it is not one softlight can have. */
    static Place read(String text) {
        Matcher m = TYPED.matcher(text.trim());
        if (!m.matches()) return null;
        int[] ip = new int[4];
        for (int i = 0; i < 4; i++) {
            ip[i] = Integer.parseInt(m.group(i + 1));
            if (ip[i] > 255) return null;
        }
        int port = m.group(5) == null ? DEFAULT_PORT : Integer.parseInt(m.group(5));
        if (port < 1 || port > 65535 || !isLocal(ip)) return null;
        return new Place("http://" + ip[0] + "." + ip[1] + "." + ip[2] + "." + ip[3] + ":" + port);
    }

    /** The networks softlight answers to (http.rs, is_local). */
    private static boolean isLocal(int[] ip) {
        return ip[0] == 10 || ip[0] == 172 && ip[1] >= 16 && ip[1] <= 31 || ip[0] == 192 && ip[1] == 168 || ip[0] == 169 && ip[1] == 254;
    }

    /** Whether a page's address is of this place. */
    boolean holds(String url) {
        return url.equals(origin) || url.startsWith(origin + "/");
    }
}
