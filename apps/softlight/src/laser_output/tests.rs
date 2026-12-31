use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::Pos2;
use sl_laser::link::Connection;

use super::*;
use crate::laser_media::{Drawing, media_of};
use crate::outputs::{BoxId, LaserBox};
use crate::state::{Setting, Value};
use crate::surfaces::{Shape, Surface};

/// A box made of memory: what it draws now, and whether it answers.
#[derive(Clone, Default)]
struct Fake {
    lit: Arc<AtomicBool>,
    dead: Arc<AtomicBool>,
}

struct Plugged(Fake);

impl Connection for Plugged {
    fn show(&mut self, order: &Order) -> Result<(), String> {
        self.0.lit.store(order.points.iter().any(sl_laser::Point::is_lit), Ordering::SeqCst);
        self.check()
    }

    fn cut(&mut self) -> Result<(), String> {
        self.0.lit.store(false, Ordering::SeqCst);
        Ok(())
    }

    fn check(&mut self) -> Result<(), String> {
        if self.0.dead.load(Ordering::SeqCst) { Err("débranché".to_owned()) } else { Ok(()) }
    }
}

fn links(fake: &Fake) -> LaserLinks {
    let fake = fake.clone();
    LaserLinks::opening(move |_| {
        let fake = fake.clone();
        Box::new(move |_| if fake.dead.load(Ordering::SeqCst) { Err("absent".to_owned()) } else { Ok(Box::new(Plugged(fake.clone())) as Box<dyn Connection>) })
    })
}

fn device(id: &str) -> LaserBox {
    LaserBox { device: Some(BoxId { id: id.to_owned(), name: id.to_owned() }), ..LaserBox::default() }
}

/// A wall that plays a circle, in the zone of a laser with a box.
fn show() -> Show {
    let mut show = Show::empty(Path::new("pas-de-materiaux"));
    show.add_surface(Surface::new("Mur", Shape::Quad([Pos2::new(8.0, 4.0), Pos2::new(12.0, 4.0), Pos2::new(12.0, 8.0), Pos2::new(8.0, 8.0)])));
    show.library.push(media_of("Cercle", Drawing::Circle));
    show.live.set(Setting::SurfaceMedia(0), Value::Media(Some(show.library.len() - 1)));
    let mut laser = Output::new_laser("Laser", Pos2::new(10.0, 6.0));
    (laser.id, laser.laser) = (1, Some(device("A")));
    show.outputs.push(laser);
    show.update(0.0);
    show
}

/// Ticks until `done`, two seconds at most.
fn until(links: &mut LaserLinks, show: &mut Show, done: impl Fn(&Show) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        show.follow_lasers();
        links.follow(show);
        if done(show) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn ready(show: &Show) -> bool {
    show.laser_boxes.state(&show.outputs[0]) == Some(&BoxState::Ready)
}

#[test]
fn the_beam_waits_for_the_switch_and_stops_with_it_and_with_the_blackout() {
    let (fake, mut show) = (Fake::default(), show());
    let mut links = links(&fake);
    assert!(show.has_laser(), "the top bar shows the switch");
    assert!(until(&mut links, &mut show, ready));
    assert!(!until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)) || !show.laser_on, "dark while the switch is off");
    assert!(!fake.lit.load(Ordering::SeqCst));
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    show.blackout = true;
    assert!(until(&mut links, &mut show, |_| !fake.lit.load(Ordering::SeqCst)));
    show.blackout = false;
    assert!(!until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)), "never lit again by itself");
}

#[test]
fn a_box_that_stops_answering_cuts_every_laser_and_never_comes_back_lit() {
    let (fake, mut show) = (Fake::default(), show());
    let mut links = links(&fake);
    assert!(until(&mut links, &mut show, ready));
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    fake.dead.store(true, Ordering::SeqCst);
    assert!(until(&mut links, &mut show, |show| !show.laser_on), "the switch goes off");
    assert!(show.laser_boxes.take_cut().is_some_and(|why| why.contains("« Laser »")));
    assert!(matches!(show.laser_boxes.state(&show.outputs[0]), Some(BoxState::Lost(_))));
}

#[test]
fn a_box_plugged_in_once_the_switch_is_on_waits_for_it_to_be_turned_on_again() {
    let (fake, mut show) = (Fake::default(), show());
    let mut links = links(&fake);
    show.light_lasers();
    assert!(until(&mut links, &mut show, |show| show.laser_boxes.state(&show.outputs[0]) == Some(&BoxState::Waiting)));
    assert!(!until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    assert!(show.laser_on, "the other lasers stay lit");
    show.cut_lasers();
    assert!(until(&mut links, &mut show, ready));
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
}

#[test]
fn an_output_switched_off_or_another_show_lets_the_box_go_dark() {
    let (fake, mut show) = (Fake::default(), show());
    let mut links = links(&fake);
    let lit = |links: &mut LaserLinks, show: &mut Show| {
        assert!(until(links, show, ready));
        show.light_lasers();
        assert!(until(links, show, |_| fake.lit.load(Ordering::SeqCst)));
    };
    lit(&mut links, &mut show);
    show.outputs[0].enabled = false;
    assert!(until(&mut links, &mut show, |_| !fake.lit.load(Ordering::SeqCst)));
    show.outputs[0].enabled = true;
    show.cut_lasers();
    lit(&mut links, &mut show);
    links.stop();
    assert!(!fake.lit.load(Ordering::SeqCst), "dark once stopped");
}

#[test]
fn a_forbidden_zone_taken_away_cuts_the_lasers() {
    let (fake, mut show) = (Fake::default(), show());
    show.outputs[0].laser.as_mut().unwrap().zones.push(crate::outputs::Zone::LOW);
    let mut links = links(&fake);
    assert!(until(&mut links, &mut show, ready));
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    show.outputs[0].laser.as_mut().unwrap().zones.clear();
    links.follow(&mut show);
    assert!(!show.laser_on && show.laser_boxes.take_cut().is_some());
    assert!(until(&mut links, &mut show, |_| !fake.lit.load(Ordering::SeqCst)));
    // Lit again on purpose, one more zone changes nothing.
    show.light_lasers();
    show.outputs[0].laser.as_mut().unwrap().zones.push(crate::outputs::Zone::LOW);
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    // Made larger, nothing; smaller or moved, cut.
    let bottom = |show: &mut Show, top: f32| show.outputs[0].laser.as_mut().unwrap().zones[0].top = top;
    bottom(&mut show, 0.5);
    links.follow(&mut show);
    assert!(show.laser_on);
    bottom(&mut show, 0.6);
    links.follow(&mut show);
    assert!(!show.laser_on, "the beam could go where it could not");
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    // Another show in place: the box goes dark without waiting.
    links.cut();
    assert!((0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(5));
        !fake.lit.load(Ordering::SeqCst)
    }));
}

#[test]
fn softlight_ending_cuts_a_box_even_after_one_that_does_not_answer() {
    /// Its first box takes longer to answer than softlight waits.
    struct Slow;
    impl Connection for Slow {
        fn show(&mut self, _: &Order) -> Result<(), String> {
            std::thread::sleep(PATIENCE * 2);
            Ok(())
        }
        fn cut(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn check(&mut self) -> Result<(), String> {
            Ok(())
        }
    }
    let (fake, mut show) = (Fake::default(), show());
    let mut second = Output::new_laser("Second", Pos2::new(10.0, 6.0));
    (second.id, second.laser) = (2, Some(device("B")));
    show.outputs.push(second);
    let plugged = fake.clone();
    let mut links = LaserLinks::opening(move |id| {
        let (slow, fake) = (id == "A", plugged.clone());
        Box::new(move |_| Ok(if slow { Box::new(Slow) as Box<dyn Connection> } else { Box::new(Plugged(fake.clone())) }))
    });
    let both = |show: &Show| show.outputs.iter().all(|o| show.laser_boxes.state(o) == Some(&BoxState::Ready));
    assert!(until(&mut links, &mut show, both));
    show.light_lasers();
    assert!(until(&mut links, &mut show, |_| fake.lit.load(Ordering::SeqCst)));
    links.stop();
    assert!(!fake.lit.load(Ordering::SeqCst), "the second box was not left lit");
}

#[test]
fn a_box_is_driven_by_one_output() {
    let mut show = show();
    let mut second = Output::new_laser("Second", Pos2::new(10.0, 6.0));
    (second.id, second.laser) = (2, Some(device("A")));
    show.outputs.push(second);
    let mut links = links(&Fake::default());
    assert!(until(&mut links, &mut show, ready));
    assert_eq!(show.laser_boxes.state(&show.outputs[1]), Some(&BoxState::Taken));
}

#[test]
fn a_search_says_when_it_is_over_and_what_answered() {
    let boxes = LaserBoxes::default();
    let found = vec![Found { id: "A".to_owned(), name: "Boîtier".to_owned() }];
    let answer = found.clone();
    boxes.look_with(move || Ok(answer));
    let end = Instant::now() + Duration::from_secs(2);
    while boxes.search().running && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(boxes.search(), Search { running: false, found: Some(Ok(found)) });
}
