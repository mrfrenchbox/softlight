//! The open laser boxes, through the library `laser-dac`: Helios and
//! LaserCube on USB, Ether Dream, IDN and LaserCube on the network. None of
//! them was tried on a real laser yet.
//!
//! `list` looks for them (a few seconds, never on the window's thread);
//! `open` gives what a `Link` opens one with. On the box itself, one last
//! filter checks each point: nothing lit in a forbidden zone, nothing at
//! all once the show is silent, whatever the library repeats.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use laser_dac::presentation::{FrameSession, default_transition};
use laser_dac::{Dac, Frame, FrameSessionConfig, LaserPoint, OutputFilter, OutputFilterContext, TransitionPlan};

use crate::guard::{Zone, allowed};
use crate::link::{Connection, Open, Order, SILENCE};
use crate::path::distance;

/// Two places closer than this need no travel between two pictures.
const JOINED: f32 = 0.05;

/// A box found on this computer or its network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What it is known by from one day to the next.
    pub id: String,
    /// Its name, for the user.
    pub name: String,
}

/// The boxes that answer now. Takes a few seconds.
pub fn list() -> Result<Vec<Found>, String> {
    let found = laser_dac::list_devices().map_err(|e| in_french(&e))?;
    Ok(found.into_iter().map(|d| Found { name: format!("{} ({})", d.name, d.kind.display_name()), id: d.id }).collect())
}

/// Opens the box `id`.
pub fn open(id: String) -> Open {
    Box::new(move |speed| {
        let dac = laser_dac::open_device(&id).map_err(|e| in_french(&e))?;
        Ok(Box::new(OpenBox::on(dac, speed)?))
    })
}

fn in_french(error: &laser_dac::Error) -> String {
    use laser_dac::Error as E;
    match error {
        E::PermissionDenied(_) if cfg!(target_os = "linux") => "Linux refuse l'accès au boîtier USB : installe la règle 70-softlight.rules (LISEZ-MOI.txt), puis rebranche-le".to_owned(),
        E::PermissionDenied(_) => "l'accès au boîtier est refusé".to_owned(),
        E::Disconnected(_) | E::Stopped => "boîtier introuvable ou débranché".to_owned(),
        E::InvalidConfig(why) => format!("réglage refusé par le boîtier : {why}"),
        other => format!("le boîtier ne répond pas : {other}"),
    }
}

/// What the last filter needs, renewed with each picture.
struct Watch {
    zones: Arc<Vec<Zone>>,
    shown: Instant,
}

struct LastFilter(Arc<Mutex<Watch>>);

impl OutputFilter for LastFilter {
    fn filter(&mut self, points: &mut [LaserPoint], _: &OutputFilterContext) {
        let watch = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let silent = watch.shown.elapsed() > SILENCE * 2;
        for p in points {
            if silent || !allowed([p.x, p.y], &watch.zones) {
                *p = LaserPoint::blanked(p.x, p.y);
            }
        }
    }
}

/// A box being driven.
struct OpenBox {
    session: FrameSession,
    watch: Arc<Mutex<Watch>>,
    armed: bool,
}

impl OpenBox {
    fn on(dac: Dac, speed: u32) -> Result<Self, String> {
        let watch = Arc::new(Mutex::new(Watch { zones: Arc::default(), shown: Instant::now() }));
        // A picture ends where it begins: a travel only between two
        // pictures that do not.
        let travel = default_transition();
        let config = FrameSessionConfig::new(speed).with_output_filter(Box::new(LastFilter(Arc::clone(&watch)))).with_transition_fn(Box::new(move |from: &LaserPoint, to: &LaserPoint, context| {
            if distance([from.x, from.y], [to.x, to.y]) < JOINED { TransitionPlan::Transition(Vec::new()) } else { travel(from, to, context) }
        }));
        let (session, _) = dac.start_frame_session(config).map_err(|e| in_french(&e))?;
        Ok(Self { session, watch, armed: false })
    }
}

impl Connection for OpenBox {
    fn show(&mut self, order: &Order) -> Result<(), String> {
        self.check()?;
        *self.watch.lock().unwrap_or_else(PoisonError::into_inner) = Watch { zones: Arc::clone(&order.zones), shown: Instant::now() };
        self.session.send_frame(Frame::new(order.points.iter().map(point).collect()));
        if !self.armed {
            self.session.control().arm().map_err(|e| in_french(&e))?;
            self.armed = true;
        }
        Ok(())
    }

    fn cut(&mut self) -> Result<(), String> {
        self.armed = false;
        // The picture goes too: nothing is left to repeat. One dark point,
        // not an empty picture: laser-dac 0.14.3 never leaves an empty one
        // on a network box (the next picture stays dark; seen in the test).
        self.session.send_frame(Frame::new(vec![LaserPoint::blanked(0.0, 0.0)]));
        self.session.control().disarm().map_err(|e| in_french(&e))
    }

    fn check(&mut self) -> Result<(), String> {
        if self.session.is_finished() { Err("boîtier introuvable ou débranché".to_owned()) } else { Ok(()) }
    }
}

fn point(p: &crate::trace::Point) -> LaserPoint {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 to 65535
    let level = |c: f32| (c.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
    let [r, g, b] = p.color.map(level);
    LaserPoint::new(p.at[0], p.at[1], r, g, b, if p.is_lit() { u16::MAX } else { 0 })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use laser_dac::protocols::ether_dream::sim::SimServer;
    use laser_dac::protocols::ether_dream::{EtherDreamBackend, FirmwareProfile};
    use laser_dac::{BackendKind, DacInfo, DacType, caps_for_dac_type};

    use super::*;
    use crate::link::{Link, LinkState};
    use crate::path::Path;
    use crate::trace::{Scan, trace};

    /// A link to a made-up Ether Dream, on this computer alone.
    fn linked(server: &SimServer) -> Link {
        let (at, seen) = (server.addr(), server.broadcast());
        Link::start(Box::new(move |speed| {
            let backend = EtherDreamBackend::with_address(at, Some(seen));
            let info = DacInfo::new("essai", "Essai", DacType::EtherDream, caps_for_dac_type(&DacType::EtherDream));
            Ok(Box::new(OpenBox::on(Dac::new(info, BackendKind::fifo(Box::new(backend)).map_err(|e| in_french(&e))?), speed)?))
        }))
        .unwrap()
    }

    fn order(zones: Vec<Zone>) -> Order {
        let square = Path::plain(&[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]], [0.0, 1.0, 0.0], true);
        Order { points: Arc::new(trace(&[square], Scan { speed: 30_000.0 }).points), zones: Arc::new(zones), speed: 30_000, lit: true }
    }

    /// The box plays for `time`, the show going on or silent; the points
    /// it was sent meanwhile that are lit, as (x, y).
    fn lit_during(server: &SimServer, link: Option<(&Link, &Order)>, time: Duration) -> Vec<(i16, i16)> {
        let before = server.with_model(|m| m.received_points().len());
        let start = Instant::now();
        while start.elapsed() < time {
            if let Some((link, order)) = link {
                link.send(order.clone());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        server.with_model(|m| m.received_points()[before..].iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).map(|p| (p.x, p.y)).collect())
    }

    #[test]
    fn a_picture_reaches_the_box_and_a_silent_show_leaves_it_dark() {
        let server = SimServer::loopback(FirmwareProfile::all().remove(0)).unwrap();
        let link = linked(&server);
        let picture = order(Vec::new());
        let lit = lit_during(&server, Some((&link, &picture)), Duration::from_millis(900));
        assert!(lit.len() > 1_000, "{} : {:?}", lit.len(), link.state());
        assert_eq!(link.state(), LinkState::Ready);
        // The show freezes: some time to notice, then not one lit point.
        let _ = lit_during(&server, None, Duration::from_millis(600));
        assert_eq!(lit_during(&server, None, Duration::from_millis(300)), []);
        // It is back, then cuts the beam.
        assert!(!lit_during(&server, Some((&link, &picture)), Duration::from_millis(500)).is_empty());
        let cut = Order { lit: false, ..picture };
        let _ = lit_during(&server, Some((&link, &cut)), Duration::from_millis(200));
        assert_eq!(lit_during(&server, Some((&link, &cut)), Duration::from_millis(300)), []);
    }

    #[test]
    fn the_box_gets_no_light_in_a_forbidden_zone() {
        let server = SimServer::loopback(FirmwareProfile::all().remove(0)).unwrap();
        let link = linked(&server);
        // The picture was not cut by the zone: the last filter does it.
        let lit = lit_during(&server, Some((&link, &order(vec![Zone { low: [-1.0, -1.0], high: [0.0, 1.0] }]))), Duration::from_millis(900));
        assert!(!lit.is_empty(), "{:?}", link.state());
        // Ether Dream counts x from the other side.
        let left = lit.iter().filter(|(x, _)| *x > 0).count();
        assert_eq!(left, 0, "of {}", lit.len());
        server.with_model(|m| {
            let now = m.now();
            m.trigger_estop(now);
        });
        drop(server);
        for _ in 0..200 {
            link.send(order(Vec::new()));
            std::thread::sleep(Duration::from_millis(10));
            if matches!(link.state(), LinkState::Lost(_)) {
                return;
            }
        }
        panic!("{:?}", link.state());
    }
}
