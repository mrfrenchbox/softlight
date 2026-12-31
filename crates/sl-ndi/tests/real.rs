//! The real NDI, both ways on this computer. On demand only: it must be
//! installed, or `NDI_RUNTIME_DIR_V6` say where it is, and the source shows
//! on the network for a few seconds.
//!
//!     cargo test --release -p sl-ndi --test real -- --ignored --nocapture

use std::time::{Duration, Instant};

use sl_ndi::{Broadcast, BroadcastState, Ndi, NdiReader, Order, Shot, sources};
use sl_video::Pixels;

const SIZE: (u32, u32) = (1920, 1080);
/// How long pictures are sent, one every 60th of a second.
const LASTS: Duration = Duration::from_secs(6);
/// NDI compresses: a level comes back a little lower, blue most of all
/// (measured with NDI 6.4: 200 comes back as 191, 255 as 240, greys within
/// 5).
const CLOSE: u8 = 16;

/// A plain Full HD picture.
struct Plain([u8; 4]);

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
        to(&self.0.repeat((SIZE.0 * SIZE.1) as usize));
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

/// The middle pixel received, red first.
fn middle(reader: &NdiReader) -> Option<[u8; 3]> {
    let picture = reader.latest()?;
    let Pixels::Rgba { data, .. } = picture.pixels() else { return None };
    assert_eq!(picture.size(), SIZE);
    let at = data.len() / 2 + (SIZE.0 * 2) as usize;
    Some([data[at], data[at + 1], data[at + 2]])
}

fn is_near(seen: Option<[u8; 3]>, wanted: [u8; 3]) -> bool {
    seen.is_some_and(|seen| seen.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= CLOSE))
}

#[test]
#[ignore = "needs the real NDI, and shows a source on the network"]
fn the_real_ndi_carries_the_picture_both_ways() {
    Ndi::here().unwrap();
    let sending = Broadcast::start("softlight - essai".to_owned());
    until("the source", || matches!(sending.state(), BroadcastState::Ready { .. }));
    let BroadcastState::Ready { name, .. } = sending.state() else { panic!("{:?}", sending.state()) };
    let found = until("the source in the list", || sources().unwrap().contains(&name));
    let receiving = NdiReader::open(name.clone());
    let joined = until("a receiver", || sending.watched());
    println!("« {name} » : vue en {found:?}, lue en {joined:?}");

    let start = Instant::now();
    let (mut sent, mut rates) = (0u32, Vec::new());
    while start.elapsed() < LASTS {
        sending.offer(Box::new(Plain([200, 100, 20, 0])));
        sent += 1;
        if start.elapsed() > LASTS / 2 {
            rates.push(receiving.rate());
        }
        let next = start + Duration::from_secs_f64(f64::from(sent) / 60.0);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    let least = rates.iter().copied().fold(f32::INFINITY, f32::min);
    println!("{sent} images envoyées ; reçues : {:.1} par seconde, au moins {least:.1} ; pixel {:?}", receiving.rate(), middle(&receiving));
    assert!(is_near(middle(&receiving), [20, 100, 200]), "colours in the right order: {:?}", middle(&receiving));
    assert!(least > 50.0, "{least}");

    sending.black(SIZE);
    println!("noir d'urgence reçu en {:?}", until("the black", || is_near(middle(&receiving), [0; 3])));
    sending.offer(Box::new(Plain([200, 100, 20, 0])));
    until("the picture again", || is_near(middle(&receiving), [20, 100, 200]));
    assert!(sending.end().wait(Duration::from_secs(5)));
    println!("noir de fin reçu en {:?}", until("black at the end", || is_near(middle(&receiving), [0; 3])));
}
