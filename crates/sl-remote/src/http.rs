//! The little of HTTP a browser needs to get the page: the head of its
//! request read without taking it from the socket (a WebSocket's is read
//! again by its library), what it asks for (`Route`), and the answers.
//! Only softlight's own page is ever given: no file of the disk can be
//! asked for.
//!
//! Called by each connection's thread (`server`).

use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream};
use std::time::{Duration, Instant};

/// Largest head read.
const MAX_HEAD: usize = 8 << 10;
/// Time a browser has to send it.
const HEAD_WITHIN: Duration = Duration::from_secs(3);

/// The page, its look and its script.
const PAGE: &str = include_str!("../page/index.html");
const STYLE: &str = include_str!("../page/remote.css");
const SCRIPT: &str = include_str!("../page/remote.js");

/// What a request wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// One of the page's texts, with its type.
    Text(&'static str, &'static str),
    /// The phone's line to softlight.
    Socket,
    /// Nothing softlight gives.
    Refused(&'static str),
}

/// Whether `ip` is of the local network (or this computer).
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_loopback() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or_else(|| v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local(), |v4| is_local(IpAddr::V4(v4))),
    }
}

/// The head of the request, left in the socket; `None` when none comes in
/// time or it is too long.
pub fn peek_head(stream: &TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
    let give_up = Instant::now() + HEAD_WITHIN;
    let mut buffer = vec![0u8; MAX_HEAD];
    while Instant::now() < give_up {
        let read = match stream.peek(&mut buffer) {
            Ok(0) => return None,
            Ok(read) => read,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => 0,
            Err(_) => return None,
        };
        let text = buffer.get(..read).unwrap_or_default();
        if let Some(end) = text.windows(4).position(|w| w == b"\r\n\r\n") {
            return text.get(..end + 4).map(|head| String::from_utf8_lossy(head).into_owned());
        }
        if read == MAX_HEAD {
            return None;
        }
        // The rest is on its way.
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

/// What the request `head` wants.
pub fn route(head: &str) -> Route {
    let mut first = head.lines().next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    if method != "GET" {
        return Route::Refused("405 Method Not Allowed");
    }
    let Some(host) = header(head, "host").filter(|h| is_plain_host(h)) else { return Route::Refused("403 Forbidden") };
    match path.split('?').next().unwrap_or_default() {
        "/" => Route::Text(PAGE, "text/html"),
        "/remote.css" => Route::Text(STYLE, "text/css"),
        "/remote.js" => Route::Text(SCRIPT, "text/javascript"),
        // Only softlight's own page may open a line.
        "/ligne" if header(head, "origin").and_then(|o| o.strip_prefix("http://")) == Some(host) => Route::Socket,
        "/ligne" => Route::Refused("403 Forbidden"),
        _ => Route::Refused("404 Not Found"),
    }
}

/// The value of a header, whatever the case of its name.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).filter_map(|line| line.split_once(':')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, value)| value.trim())
}

/// Whether the browser was sent here by address, or by a name of the local
/// network: a site on the Internet cannot pass itself off as softlight by
/// pointing its own name at this computer.
fn is_plain_host(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or(host, |(name, port)| if port.bytes().all(|b| b.is_ascii_digit()) { name } else { host });
    let name = name.trim_start_matches('[').trim_end_matches(']');
    name.parse::<IpAddr>().is_ok() || name.eq_ignore_ascii_case("localhost") || name.to_ascii_lowercase().ends_with(".local")
}

/// Answers with a text, or with a refusal, and ends the exchange.
pub fn answer(mut stream: TcpStream, head: &str, route: Route) {
    // Taken from the socket first: closing with something unread would
    // make the browser drop the answer.
    let mut unread = vec![0u8; head.len()];
    let _ = stream.set_write_timeout(Some(HEAD_WITHIN));
    if stream.read_exact(&mut unread).is_err() {
        return;
    }
    let (status, kind, body) = match route {
        Route::Text(body, kind) => ("200 OK", kind, body),
        Route::Refused(status) => (status, "text/plain", "softlight : rien ici"),
        Route::Socket => return,
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'self'; script-src 'self'; connect-src 'self' ws:; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    // Best effort: the phone may be gone.
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes()));
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(path: &str, headers: &str) -> String {
        format!("GET {path} HTTP/1.1\r\n{headers}\r\n")
    }

    #[test]
    fn only_the_local_network_is_answered() {
        for ip in ["192.168.1.20", "10.0.0.3", "172.16.4.1", "127.0.0.1", "169.254.3.4", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.2"] {
            assert!(is_local(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "172.32.0.1", "2001:db8::1", "::ffff:8.8.8.8", "0.0.0.0"] {
            assert!(!is_local(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn the_page_and_its_two_files_are_all_there_is() {
        let host = "Host: 192.168.1.5:8765\r\n";
        assert!(matches!(route(&request("/", host)), Route::Text(_, "text/html")));
        assert!(matches!(route(&request("/?x=1", host)), Route::Text(_, "text/html")));
        assert!(matches!(route(&request("/remote.js", host)), Route::Text(_, "text/javascript")));
        assert_eq!(route(&request("/../../etc/passwd", host)), Route::Refused("404 Not Found"));
        assert_eq!(route("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"), Route::Refused("405 Method Not Allowed"));
        assert_eq!(route(""), Route::Refused("405 Method Not Allowed"));
    }

    #[test]
    fn another_site_cannot_open_a_line_or_borrow_the_address() {
        let from = |origin: &str| route(&request("/ligne", &format!("Host: 192.168.1.5:8765\r\nOrigin: {origin}\r\n")));
        assert_eq!(from("http://192.168.1.5:8765"), Route::Socket);
        assert_eq!(from("http://exemple.com"), Route::Refused("403 Forbidden"));
        assert_eq!(route(&request("/ligne", "Host: 192.168.1.5:8765\r\n")), Route::Refused("403 Forbidden"), "no origin");
        assert_eq!(route(&request("/", "Host: exemple.com\r\n")), Route::Refused("403 Forbidden"));
        assert_eq!(route(&request("/", "")), Route::Refused("403 Forbidden"), "no host");
        assert!(matches!(route(&request("/", "host: regie.local:8765\r\n")), Route::Text(..)));
    }
}
