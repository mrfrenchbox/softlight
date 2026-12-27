//! Tests with real sockets on this computer: a browser made up here.

use super::*;
use std::io::{Read, Write};
use tungstenite::client::IntoClientRequest;

const PATIENCE: Duration = Duration::from_secs(10);

struct Bench {
    server: Server,
    port: u16,
}

type Line = WebSocket<TcpStream>;

impl Bench {
    /// On a port the system chooses.
    fn new(phones: Vec<Phone>) -> Self {
        let server = Server::start(0, phones, None).unwrap();
        let port = until(|| server.port());
        Self { server, port }
    }

    fn get(&self, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn line(&self) -> Line {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut request = format!("ws://127.0.0.1:{}/ligne", self.port).into_client_request().unwrap();
        request.headers_mut().insert("Origin", format!("http://127.0.0.1:{}", self.port).parse().unwrap());
        tungstenite::client(request, stream).unwrap().0
    }

    fn next(&self) -> Event {
        until(|| {
            let mut event = None;
            self.server.drain(1, &mut |e| event = Some(e));
            event
        })
    }

    fn nothing_comes(&self) {
        std::thread::sleep(LOOK_EVERY * 3);
        self.server.drain(usize::MAX, &mut |e| panic!("{e:?}"));
    }
}

fn until<T>(mut look: impl FnMut() -> Option<T>) -> T {
    let give_up = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < give_up, "nothing came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn say(line: &mut Line, text: &str) {
    line.send(Message::text(text)).unwrap();
}

fn hear(line: &mut Line) -> serde_json::Value {
    loop {
        if let Message::Text(text) = line.read().unwrap() {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

/// Pairs a phone named `name`; its token.
fn pair(bench: &Bench, line: &mut Line, name: &str) -> String {
    say(line, &json!({ "t": "pair", "code": bench.server.code(), "name": name }).to_string());
    let paired = hear(line);
    assert_eq!(paired["t"], "paired");
    assert_eq!(hear(line)["t"], "welcome");
    assert!(matches!(bench.next(), Event::Arrived { name: n, .. } if n == name));
    paired["token"].as_str().unwrap().to_owned()
}

#[test]
fn a_browser_gets_the_page_and_nothing_else() {
    let bench = Bench::new(Vec::new());
    let page = bench.get(&format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n", bench.port));
    assert!(page.starts_with("HTTP/1.1 200 OK") && page.contains("softlight") && page.contains("Content-Security-Policy"), "{page}");
    let other = bench.get("GET /show.softlight HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(other.starts_with("HTTP/1.1 404"), "{other}");
    let site = bench.get("GET / HTTP/1.1\r\nHost: exemple.com\r\n\r\n");
    assert!(site.starts_with("HTTP/1.1 403"), "{site}");
}

#[test]
fn a_phone_that_is_not_paired_does_nothing() {
    let bench = Bench::new(Vec::new());
    let mut line = bench.line();
    say(&mut line, r#"{"t":"go"}"#);
    say(&mut line, r#"{"t":"hello","token":""}"#);
    assert_eq!(hear(&mut line)["why"], "unknown");
    let wrong = if bench.server.code() == "000000" { "000001" } else { "000000" };
    say(&mut line, &json!({ "t": "pair", "code": wrong, "name": "x" }).to_string());
    assert_eq!(hear(&mut line)["why"], "code");
    say(&mut line, r#"{"t":"blackout","on":true}"#);
    bench.nothing_comes();
    assert!(bench.server.phones().is_empty());
}

#[test]
fn a_paired_phone_plays_sees_the_show_and_is_known_next_time() {
    let bench = Bench::new(Vec::new());
    let mut line = bench.line();
    let token = pair(&bench, &mut line, "Pixel");
    say(&mut line, r#"{"t":"scene","r":4,"i":2}"#);
    assert!(matches!(bench.next(), Event::Asked { guest: false, order: Order::Scene { lists: 4, index: 2 }, .. }));
    bench.server.publish(r#"{"t":"show","bpm":128}"#.to_owned());
    assert_eq!(hear(&mut line)["bpm"], 128);
    let saved = bench.server.take_changed().unwrap();
    assert_eq!((saved.len(), bench.server.connected()), (1, 1));
    line.close(None).unwrap();
    assert!(matches!(bench.next(), Event::Left { name, .. } if name == "Pixel"));
    // softlight started again: the phone only says who it is.
    let again = Bench::new(saved);
    let mut line = again.line();
    say(&mut line, &json!({ "t": "hello", "token": token }).to_string());
    assert_eq!(hear(&mut line)["t"], "welcome");
    assert!(matches!(again.next(), Event::Arrived { .. }));
}

#[test]
fn a_phone_lent_to_a_guest_or_removed_is_told_at_once() {
    let bench = Bench::new(Vec::new());
    let mut line = bench.line();
    pair(&bench, &mut line, "Ami");
    let id = bench.server.phones()[0].id;
    bench.server.set_guest(id, true);
    let told = hear(&mut line);
    assert_eq!((told["t"].as_str(), told["guest"].as_bool()), (Some("welcome"), Some(true)));
    say(&mut line, r#"{"t":"go"}"#);
    assert!(matches!(bench.next(), Event::Asked { guest: true, order: Order::Go, .. }));
    bench.server.remove(id);
    assert_eq!(hear(&mut line)["why"], "unknown");
    assert!(matches!(bench.next(), Event::Left { .. }));
    assert_eq!(bench.server.connected(), 0);
}

#[test]
fn a_phone_that_goes_silent_is_gone() {
    let bench = Bench::new(Vec::new());
    let mut line = bench.line();
    pair(&bench, &mut line, "Loin");
    say(&mut line, r#"{"t":"cue","r":0,"i":0,"down":true}"#);
    assert!(matches!(bench.next(), Event::Asked { .. }));
    // Its Wi-Fi is lost: the line stays open, nothing comes.
    let since = Instant::now();
    assert!(matches!(bench.next(), Event::Left { .. }));
    assert!(since.elapsed() < SILENT_AFTER + Duration::from_secs(1));
}

#[test]
fn a_flood_is_cut_down_but_a_finger_lifted_always_passes() {
    let mut allowance = Allowance::new(Instant::now());
    let now = allowance.at;
    let passed = (0..500).filter(|_| allowance.take(now)).count();
    assert_eq!(passed, 90);
    assert!(allowance.take(now + Duration::from_millis(20)));
    let bench = Bench::new(Vec::new());
    let mut line = bench.line();
    pair(&bench, &mut line, "Fou");
    for _ in 0..400 {
        say(&mut line, r#"{"t":"tap"}"#);
    }
    say(&mut line, r#"{"t":"cue","r":0,"i":1,"down":false}"#);
    let mut taps = 0;
    while !matches!(bench.next(), Event::Asked { order: Order::Cue { down: false, .. }, .. }) {
        taps += 1;
    }
    assert!((90..400).contains(&taps), "{taps}");
    assert!(bench.server.dropped() > 0);
}

#[test]
fn turned_off_the_port_is_free_again_and_a_taken_port_is_said() {
    let bench = Bench::new(Vec::new());
    let port = bench.port;
    let second = Server::start(port, Vec::new(), None).unwrap();
    let why = until(|| second.error());
    assert!(why.contains("un autre programme"), "{why}");
    drop(second);
    drop(bench);
    // At once: the first one's thread is still leaving.
    let again = Server::start(port, Vec::new(), None).unwrap();
    assert_eq!(until(|| again.port()), port);
}
