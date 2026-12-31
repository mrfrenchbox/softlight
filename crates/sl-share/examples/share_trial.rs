//! Tries a real way of sharing pictures, outside softlight: NDI, or what
//! this computer's programs use (Spout on Windows, Syphon on a Mac). By
//! hand only: a source shows on the network, or to the other programs.
//!
//!     cargo run --release -p sl-share --example share_trial -- <ndi|local> <what>
//!
//! - `both`: softlight sends to itself; ends with an error if a picture is
//!   wrong, late or not black when it must be. On the computers of a
//!   build service (`CI` is set), too few pictures a second is only a
//!   warning: they are virtual and shared, their speed says little.
//! - `list`: the sources there are.
//! - `send <name> <seconds>`: a moving picture, for another program: red on
//!   the left, green on the right, a white square at the top left.
//! - `read <name> <file.ppm>`: the picture of another program, in a file.
//!
//! On a Mac, Syphon's framework must be in `target/<profile>/Frameworks`
//! (`packaging/macos/fabriquer-syphon.sh`).

#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used, clippy::panic)] // a trial

use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_share::{Broadcast, BroadcastState, Order, ShareReader, Shot, Way};
use sl_video::Pixels;

const SIZE: (u32, u32) = (1920, 1080);
/// How long pictures are sent, one every 60th of a second.
const LASTS: Duration = Duration::from_secs(6);
/// Pictures received each second, at least, out of 60 sent.
const RATE: f32 = 50.0;
/// The same on a build service. Fewer, and new pictures are not noticed: a
/// still one is read again once a second.
const RATE_ON_CI: f32 = 5.0;
/// NDI compresses: a level comes back a little lower, blue most of all
/// (measured with NDI 6.4: 200 comes back as 191, 255 as 240, greys within
/// 5). The others change nothing.
const fn close(way: Way) -> u8 {
    match way {
        Way::Ndi => 16,
        Way::Local => 0,
    }
}

/// A Full HD picture.
struct Plain(Vec<u8>);

impl Plain {
    /// One colour, blue first; the fourth byte must never matter.
    fn of(color: [u8; 4]) -> Arc<Self> {
        Arc::new(Self(color.repeat((SIZE.0 * SIZE.1) as usize)))
    }

    /// Red then green, a white square at the top left, a blue line that goes
    /// down.
    fn moving(step: u32) -> Arc<Self> {
        let pixel = |x: u32, y: u32| match (x, y) {
            (..200, ..200) => [255, 255, 255, 0],
            _ if y.abs_diff(step * 4 % SIZE.1) < 6 => [255, 0, 0, 0],
            (..960, _) => [0, 0, 255, 0],
            _ => [0, 255, 0, 0],
        };
        Arc::new(Self((0..SIZE.1).flat_map(|y| (0..SIZE.0).flat_map(move |x| pixel(x, y))).collect()))
    }
}

impl Shot for Plain {
    fn size(&self) -> (u32, u32) {
        SIZE
    }
    fn stride(&self) -> u32 {
        SIZE.0 * 4
    }
    fn order(&self) -> Order {
        Order::Bgrx
    }
    fn read(&self, to: &mut dyn FnMut(&[u8])) {
        to(&self.0);
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(15), "never came: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
    start.elapsed()
}

/// The colour received at (`x`, `y`), red first, once pictures have the
/// right size.
fn at(reader: &ShareReader, x: u32, y: u32) -> Option<[u8; 3]> {
    let picture = reader.latest().filter(|picture| picture.size() == SIZE)?;
    let Pixels::Rgba { data, .. } = picture.pixels() else { return None };
    let at = ((y * SIZE.0 + x) * 4) as usize;
    Some([data[at], data[at + 1], data[at + 2]])
}

fn both(way: Way) {
    let is = |seen: Option<[u8; 3]>, wanted: [u8; 3]| seen.is_some_and(|seen| seen.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= close(way)));
    let sending = Broadcast::start(way, "softlight - essai é".to_owned());
    until("the source", || matches!(sending.state(), BroadcastState::Ready { .. }));
    let BroadcastState::Ready { name, .. } = sending.state() else { panic!("{:?}", sending.state()) };
    let found = until("the source in the list", || way.sources().unwrap().contains(&name));
    let receiving = ShareReader::open(way, name.clone());
    let joined = until("a receiver", || sending.watched());
    println!("« {name} » : vue en {found:?}, lue en {joined:?}");

    let color = Plain::of([200, 100, 20, 0]);
    let start = Instant::now();
    let (mut sent, mut rates) = (0u32, Vec::new());
    while start.elapsed() < LASTS {
        sending.offer(color.clone());
        sent += 1;
        if start.elapsed() > LASTS / 2 {
            rates.push(receiving.rate());
        }
        let next = start + Duration::from_secs_f64(f64::from(sent) / 60.0);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    let least = rates.iter().copied().fold(f32::INFINITY, f32::min);
    println!("{sent} images envoyées ; reçues : {:.1} par seconde, au moins {least:.1} ; pixel {:?}", receiving.rate(), at(&receiving, 960, 540));
    assert!(is(at(&receiving, 960, 540), [20, 100, 200]), "colours in the right order: {:?}", at(&receiving, 960, 540));

    sending.offer(Plain::moving(100));
    until("the right way up", || is(at(&receiving, 50, 50), [255; 3]) && is(at(&receiving, 50, 1000), [255, 0, 0]) && is(at(&receiving, 1800, 50), [0, 255, 0]));
    sending.black(SIZE);
    println!("noir d'urgence reçu en {:?}", until("the black", || is(at(&receiving, 960, 540), [0; 3])));
    sending.offer(color);
    until("the picture again", || is(at(&receiving, 960, 540), [20, 100, 200]));
    assert!(sending.end().wait(Duration::from_secs(5)));
    println!("noir de fin reçu en {:?}", until("black at the end", || is(at(&receiving, 960, 540), [0; 3])));
    until("the source gone from the list", || !way.sources().unwrap().contains(&name));
    let ci = std::env::var_os("CI").is_some();
    if least <= RATE {
        println!("{}trop peu d'images reçues : {least:.1} par seconde au moins, {RATE} attendues", if ci { "::warning::" } else { "" });
    }
    assert!(least > if ci { RATE_ON_CI } else { RATE }, "{least}");
    println!("{}", if least > RATE { "tout est bon" } else { "tout est bon, sauf la vitesse" });
}

/// What tells a slow computer from a slow way: its processors, how long a
/// short pause really lasts, and Syphon's steps without any pause.
fn measures(way: Way) {
    const PAUSES: u32 = 100;
    let start = Instant::now();
    (0..PAUSES).for_each(|_| std::thread::sleep(Duration::from_millis(2)));
    println!("{:?} processeurs ; une pause de 2 ms dure {:?}", std::thread::available_parallelism().map(std::num::NonZero::get), start.elapsed() / PAUSES);
    #[cfg(target_os = "macos")]
    if way == Way::Local {
        let [sent, seen, read] = sl_share::syphon_stages().unwrap();
        println!("Syphon sans pause, par image : envoyée en {sent:?}, vue en {seen:?}, lue en {read:?}");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = way;
}

fn send(way: Way, name: &str, seconds: u32) {
    let sending = Broadcast::start(way, name.to_owned());
    let steps: Vec<_> = (0..60).map(|step| Plain::moving(step * 4)).collect();
    let start = Instant::now();
    for step in 0..seconds * 60 {
        sending.offer(steps[step as usize % steps.len()].clone());
        std::thread::sleep((start + Duration::from_secs_f64(f64::from(step + 1) / 60.0)).saturating_duration_since(Instant::now()));
    }
    println!("{:?}", sending.state());
    sending.end().wait(Duration::from_secs(5));
}

fn read(way: Way, name: &str, file: &str) {
    let reader = ShareReader::open(way, name.to_owned());
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(6) {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("{:?}, {:.1} images par seconde", reader.status(), reader.rate());
    let picture = reader.latest().expect("no picture came");
    let Pixels::Rgba { data, opaque } = picture.pixels() else { panic!("not plain pixels") };
    println!("{:?}, opaque : {opaque}", picture.size());
    let mut out = format!("P6 {} {} 255\n", picture.size().0, picture.size().1).into_bytes();
    out.extend(data.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, _]| [r, g, b]));
    std::fs::write(file, out).unwrap();
}

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let trial = std::thread::spawn(move || {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let way = match words.first() {
            Some(&"ndi") => Way::Ndi,
            Some(&"local") => Way::Local,
            _ => panic!("ndi or local?"),
        };
        match words[1..] {
            ["both"] => {
                measures(way);
                both(way);
            }
            ["list"] => println!("{:?}", way.sources()),
            ["send", name, seconds] => send(way, name, seconds.parse().unwrap()),
            ["read", name, file] => read(way, name, file),
            _ => panic!("both, list, send <name> <seconds> or read <name> <file.ppm>?"),
        }
    });
    while !trial.is_finished() {
        listen();
    }
    if trial.join().is_err() {
        std::process::exit(1);
    }
}

/// Lets the system's news reach the main thread, as softlight's window does:
/// Syphon's sources are announced that way.
fn listen() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSDate, NSRunLoop};
        NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.05));
    }
    std::thread::sleep(Duration::from_millis(5));
}
