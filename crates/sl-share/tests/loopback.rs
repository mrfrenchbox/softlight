//! Both ways through a runtime loaded like the real one
//! (`tests/fake/runtime.rs`): what is sent is received, black included.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sl_share::{Broadcast, BroadcastState, Ndi, ShareReader, Order, Shot, sources_of};
use sl_video::{LiveStatus, Pixels};

/// Lines longer than the picture, as the graphics card gives them.
const STRIDE: u32 = 256;

struct Plain {
    size: (u32, u32),
    order: Order,
    data: Vec<u8>,
}

impl Plain {
    /// The first pixel `first`, the last one `last`, and padding between
    /// the lines that must never be seen.
    fn boxed(size: (u32, u32), order: Order, first: [u8; 4], last: [u8; 4]) -> Arc<Self> {
        let mut data = vec![0x77; (STRIDE * size.1) as usize];
        data[..4].copy_from_slice(&first);
        let end = ((size.1 - 1) * STRIDE + (size.0 - 1) * 4) as usize;
        data[end..end + 4].copy_from_slice(&last);
        Arc::new(Self { size, order, data })
    }
}

impl Shot for Plain {
    fn size(&self) -> (u32, u32) {
        self.size
    }
    fn stride(&self) -> u32 {
        STRIDE
    }
    fn order(&self) -> Order {
        self.order
    }
    fn read(&self, to: &mut dyn FnMut(&[u8])) {
        to(&self.data);
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(8);
    while !done() {
        assert!(Instant::now() < limit, "never came: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn broadcast(ndi: &Ndi, name: &str) -> Broadcast {
    let ndi = ndi.clone();
    Broadcast::start_with(name.to_owned(), move || Ok(ndi.clone()))
}

fn reader(ndi: &Ndi, name: &str) -> ShareReader {
    let ndi = ndi.clone();
    ShareReader::open_with(name.to_owned(), move || Ok(ndi.clone()))
}

/// A picture: its size, its first pixel and its last one.
type Seen = ((u32, u32), [u8; 3], [u8; 3]);

/// The reader's picture.
fn seen(reader: &ShareReader) -> Option<Seen> {
    let picture = reader.latest()?;
    let Pixels::Rgba { data, opaque: true } = picture.pixels() else { return None };
    assert_eq!(data.len(), (picture.size().0 * picture.size().1 * 4) as usize, "lines one against the other");
    let end = data.len() - 4;
    Some((picture.size(), [data[0], data[1], data[2]], [data[end], data[end + 1], data[end + 2]]))
}

#[test]
fn what_is_sent_is_received_and_ends_in_black() {
    let ndi = sl_share::fake::runtime().expect("rustc builds the made-up runtime");
    let sending = broadcast(&ndi, "aller-retour");
    until("the source", || matches!(sending.state(), BroadcastState::Ready { .. }));
    let BroadcastState::Ready { name, watchers: Some(0) } = sending.state() else { panic!("{:?}", sending.state()) };
    assert_eq!(name, "PC-FAUX (aller-retour)");
    assert!(!sending.watched(), "nobody receives: no picture to make");
    assert!(sources_of(&ndi).unwrap().contains(&name));

    let receiving = reader(&ndi, &name);
    until("a receiver", || sending.watched());
    sending.offer(Plain::boxed((60, 3), Order::Bgrx, [1, 2, 3, 0], [4, 5, 6, 0]));
    until("the picture", || seen(&receiving) == Some(((60, 3), [3, 2, 1], [6, 5, 4])));
    assert_eq!(receiving.status(), LiveStatus::Playing);
    sending.offer(Plain::boxed((10, 2), Order::Rgbx, [9, 8, 7, 0], [6, 5, 4, 0]));
    until("another size", || seen(&receiving) == Some(((10, 2), [9, 8, 7], [6, 5, 4])));

    sending.black((10, 2));
    until("the emergency black", || seen(&receiving) == Some(((10, 2), [0; 3], [0; 3])));
    sending.offer(Plain::boxed((10, 2), Order::Rgbx, [9; 4], [9; 4]));
    until("the picture again", || seen(&receiving) == Some(((10, 2), [9; 3], [9; 3])));
    assert!(sending.end().wait(Duration::from_secs(5)));
    until("black at the end", || seen(&receiving) == Some(((10, 2), [0; 3], [0; 3])));
}

#[test]
fn a_source_that_goes_is_said_absent_and_is_found_again() {
    let ndi = sl_share::fake::runtime().expect("rustc builds the made-up runtime");
    let receiving = reader(&ndi, "PC-FAUX (revenante)");
    assert_eq!(receiving.status(), LiveStatus::Starting);
    until("absent", || receiving.status() == LiveStatus::Absent);
    let sending = broadcast(&ndi, "revenante");
    until("a receiver", || sending.watched());
    sending.offer(Plain::boxed((4, 4), Order::Rgbx, [5; 4], [5; 4]));
    until("its picture", || receiving.status() == LiveStatus::Playing);
    drop(sending);
    until("absent again", || receiving.status() == LiveStatus::Absent);
    assert!(receiving.latest().is_some(), "the last picture stays");
    assert!(receiving.rate().abs() < f32::EPSILON);
}

#[test]
fn a_shot_that_lies_about_its_size_is_not_sent() {
    let ndi = sl_share::fake::runtime().expect("rustc builds the made-up runtime");
    let sending = broadcast(&ndi, "menteuse");
    until("the source", || matches!(sending.state(), BroadcastState::Ready { .. }));
    let receiving = reader(&ndi, "PC-FAUX (menteuse)");
    until("a receiver", || sending.watched());
    sending.offer(Arc::new(Plain { size: (60, 1000), order: Order::Rgbx, data: vec![0; 64] }));
    std::thread::sleep(Duration::from_millis(100));
    assert!(receiving.latest().is_none());
}

#[test]
fn two_broadcasts_of_the_same_name_say_so_and_the_second_takes_over() {
    let ndi = sl_share::fake::runtime().expect("rustc builds the made-up runtime");
    let first = broadcast(&ndi, "double");
    until("the first", || matches!(first.state(), BroadcastState::Ready { .. }));
    let second = broadcast(&ndi, "double");
    until("a refusal", || matches!(second.state(), BroadcastState::Failed(_)));
    drop(first);
    until("the second", || matches!(second.state(), BroadcastState::Ready { .. }));
}

#[test]
fn without_ndi_both_ways_say_so_and_nothing_breaks() {
    let missing = || Err::<Ndi, _>("NDI n'est pas installé".to_owned());
    let (receiving, sending) = (ShareReader::open_with("PC (a)".into(), missing), Broadcast::start_with("a".into(), missing));
    until("words", || receiving.status() == LiveStatus::Failed("NDI n'est pas installé".into()));
    until("words", || sending.state() == BroadcastState::Failed("NDI n'est pas installé".into()));
    sending.offer(Plain::boxed((4, 4), Order::Rgbx, [5; 4], [5; 4]));
    assert!(!sending.watched());
}
