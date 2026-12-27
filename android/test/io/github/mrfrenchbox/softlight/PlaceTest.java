package io.github.mrfrenchbox.softlight;

/** Run by packaging/android/fabriquer-apk.sh, without a phone or a library. */
public final class PlaceTest {
    public static void main(String[] args) {
        same("http://192.168.1.20:8765", "192.168.1.20");
        same("http://10.0.0.3:9000", " http://10.0.0.3:9000/ ");
        same("http://172.16.0.1:8765", "172.16.0.1:8765");
        for (String no : new String[] {"", "8.8.8.8", "172.32.0.1", "127.0.0.1", "192.168.1.256", "192.168.1.2:0", "192.168.1.2:70000", "exemple.com", "https://192.168.1.2", "192.168.1.2/autre", "192.168.1.2@8.8.8.8"}) {
            check(Place.read(no) == null, no);
        }
        Place place = Place.read("192.168.1.2");
        check(place.holds("http://192.168.1.2:8765/"), "its page");
        check(!place.holds("http://192.168.1.2:87650/"), "another port");
        check(!place.holds("http://192.168.1.2:8765@8.8.8.8/"), "a disguised address");
        System.out.println("PlaceTest : ok");
    }

    private static void same(String expected, String typed) {
        Place place = Place.read(typed);
        check(place != null && place.origin.equals(expected), typed);
    }

    private static void check(boolean right, String what) {
        if (!right) throw new AssertionError(what);
    }
}
