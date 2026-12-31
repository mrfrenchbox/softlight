//! A stand-in for MadMapper on this computer, made from its documentation
//! (docs.madmapper.com, « Live Performance & Control » and « OSC Commands »,
//! read on 31 December 2026): controls made by hand on softlight's
//! addresses, a port it listens on, and the port its feedback goes to when
//! « Handle Feedback » is ticked. What the documentation does not say is
//! taken at its worst: every number comes back as a decimal, rounded, and a
//! button says 1 when pressed and 0 when let go.
//!
//! It proves softlight's side of the link, not the real MadMapper.

use std::net::UdpSocket;

use rosc::{OscMessage, OscPacket, OscType};

use super::*;

/// How long MadMapper is waited for.
const STEP: Duration = Duration::from_millis(2);

/// One control of its « Control List »: an address, and what it sets.
struct Control {
    address: &'static str,
    values: Vec<f32>,
}

struct MadMapper {
    socket: UdpSocket,
    /// « Feedback port »: softlight's.
    feedback: SocketAddrV4,
    controls: Vec<Control>,
}

impl MadMapper {
    /// The three controls of the sheet (`docs/fiche-madmapper.md`).
    fn open(feedback_port: u16) -> Self {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        socket.set_read_timeout(Some(STEP)).unwrap();
        let control = |address, values: &[f32]| Control { address, values: values.to_vec() };
        let controls = vec![control("/softlight/tempo", &[120.0]), control("/softlight/scene", &[1.0]), control("/softlight/color", &[1.0, 1.0, 1.0, 1.0])];
        Self { socket, feedback: SocketAddrV4::new(Ipv4Addr::LOCALHOST, feedback_port), controls }
    }

    fn port(&self) -> u16 {
        self.socket.local_addr().unwrap().port()
    }

    fn value(&self, address: &str) -> &[f32] {
        &self.controls.iter().find(|c| c.address == address).unwrap().values
    }

    /// Sends a control's value to the feedback port.
    fn tell(&self, address: &str, values: &[f32]) {
        let args = values.iter().map(|v| OscType::Float((v * 100.0).round() / 100.0)).collect();
        let packet = rosc::encoder::encode(&OscPacket::Message(OscMessage { addr: address.to_owned(), args })).unwrap();
        self.socket.send_to(&packet, self.feedback).unwrap();
    }

    /// Takes what came: each control set, and its feedback sent.
    fn run(&mut self) {
        let mut buffer = [0; 1024];
        while let Ok(length) = self.socket.recv(&mut buffer) {
            let (_, OscPacket::Message(message)) = rosc::decoder::decode_udp(&buffer[..length]).unwrap() else { continue };
            let values: Vec<f32> = message
                .args
                .iter()
                .filter_map(|arg| match arg {
                    OscType::Float(v) => Some(*v),
                    #[allow(clippy::cast_precision_loss)] // a scene's number
                    OscType::Int(v) => Some(*v as f32),
                    _ => None,
                })
                .collect();
            let Some(control) = self.controls.iter_mut().find(|c| c.address == message.addr) else { continue };
            // A colour told without its transparency keeps the one it has.
            for (own, told) in control.values.iter_mut().zip(values) {
                *own = told;
            }
            let (address, now) = (control.address, control.values.clone());
            self.tell(address, &now);
        }
    }

    /// Somebody moves a control in MadMapper.
    fn moved(&mut self, address: &'static str, values: &[f32]) {
        self.controls.iter_mut().find(|c| c.address == address).unwrap().values = values.to_vec();
        self.tell(address, values);
    }
}

/// softlight and MadMapper linked both ways, softlight led by `lead`.
fn linked(lead: Lead, show: &Show) -> (Osc, MadMapper) {
    // softlight's port first, for MadMapper to know it; then MadMapper's.
    let mut osc = Osc::start(Choice { on: true, listen: 0, lead, ..Choice::default() }, show);
    let madmapper = MadMapper::open(osc.status().listening.unwrap());
    osc.set(Choice { to: SocketAddrV4::new(Ipv4Addr::LOCALHOST, madmapper.port()), ..osc.choice }, show);
    (osc, madmapper)
}

/// Both run, fifty times a second of the show, for `seconds` from `now`.
fn play(osc: &mut Osc, madmapper: &mut MadMapper, show: &mut Show, now: &mut f64, seconds: f64) {
    let end = *now + seconds;
    while *now < end {
        osc.exchange(show, *now);
        madmapper.run();
        *now += 0.02;
        show.update(*now);
    }
}

/// Runs both until `done`, or fails.
fn until(osc: &mut Osc, madmapper: &mut MadMapper, show: &mut Show, now: &mut f64, what: &str, done: impl Fn(&Show, &MadMapper) -> bool) {
    let started = Instant::now();
    while !done(show, madmapper) {
        assert!(started.elapsed() < LONG, "{what}");
        play(osc, madmapper, show, now, 0.02);
    }
}

#[test]
fn madmapper_follows_softlight() {
    let mut show = show();
    let (mut osc, mut madmapper) = linked(Lead::Softlight, &show);
    let mut now = 10.0;
    show.set_bpm(128.5);
    show.launch_scene(2);
    show.set_from_controller(Setting::FixtureColor(0), Value::Color(egui::Color32::from_rgb(255, 0, 51)));
    until(&mut osc, &mut madmapper, &mut show, &mut now, "tempo, scène et couleur", |_, m| m.value("/softlight/tempo") == [128.5] && m.value("/softlight/scene") == [3.0] && m.value("/softlight/color") == [1.0, 0.0, 0.2, 1.0]);
    let launches = show.happened().launches;
    madmapper.moved("/softlight/scene", &[1.0]);
    play(&mut osc, &mut madmapper, &mut show, &mut now, 1.5);
    assert_eq!((show.happened().launches, show.current_scene), (launches, Some(2)), "softlight leads: it follows nothing");
}

#[test]
fn softlight_follows_madmapper() {
    let mut show = show();
    let (mut osc, mut madmapper) = linked(Lead::Other, &show);
    let mut now = 10.0;
    madmapper.moved("/softlight/scene", &[2.0]);
    madmapper.moved("/softlight/tempo", &[97.0]);
    // Its colours have a transparency, which softlight leaves alone.
    madmapper.moved("/softlight/color", &[0.0, 0.0, 1.0, 0.3]);
    let blue = Value::Color(egui::Color32::from_rgb(0, 0, 255));
    until(&mut osc, &mut madmapper, &mut show, &mut now, "scène, tempo et couleur", |s, _| s.current_scene == Some(1) && s.bpm == 97.0 && s.live.get(Setting::FixtureColor(0)) == Some(&blue));
    play(&mut osc, &mut madmapper, &mut show, &mut now, 1.0);
    assert_eq!(osc.status().counts.sent, 0, "it tells nothing");
}

#[test]
fn both_lead_and_nothing_goes_round_in_circles() {
    let mut show = show();
    let (mut osc, mut madmapper) = linked(Lead::Both, &show);
    let mut now = 10.0;
    play(&mut osc, &mut madmapper, &mut show, &mut now, 0.2);
    // A tempo dragged: MadMapper repeats each step, rounded, a moment late.
    for step in 0..40u8 {
        show.set_bpm(120.0 + f32::from(step) * 0.173);
        play(&mut osc, &mut madmapper, &mut show, &mut now, 0.06);
    }
    let dragged = 120.0 + 39.0 * 0.173;
    show.launch_scene(3);
    show.set_from_controller(Setting::FixtureColor(0), Value::Color(egui::Color32::from_rgb(201, 7, 33)));
    let launches = show.happened().launches;
    play(&mut osc, &mut madmapper, &mut show, &mut now, 3.0);
    assert!((show.bpm - dragged).abs() < 1e-3, "the tempo stays where it was put: {} au lieu de {dragged}", show.bpm);
    assert_eq!(show.happened().launches, launches, "the scene is launched once");
    assert_eq!(show.live.get(Setting::FixtureColor(0)), Some(&Value::Color(egui::Color32::from_rgb(201, 7, 33))), "the colour is not worn by the way");
    let sent = osc.status().counts.sent;
    play(&mut osc, &mut madmapper, &mut show, &mut now, 3.0);
    assert_eq!(osc.status().counts.sent, sent, "nothing more to tell");
    // Then MadMapper's turn.
    madmapper.moved("/softlight/scene", &[1.0]);
    until(&mut osc, &mut madmapper, &mut show, &mut now, "la scène de MadMapper", |s, _| s.current_scene == Some(0));
    play(&mut osc, &mut madmapper, &mut show, &mut now, 1.0);
    assert_eq!(show.happened().launches, launches + 1, "once too");
}

#[test]
fn a_button_launches_when_pressed_not_when_let_go() {
    let mut show = show();
    let (mut osc, mut madmapper) = linked(Lead::Other, &show);
    let mut now = 10.0;
    madmapper.tell("/softlight/scene/3", &[1.0]);
    until(&mut osc, &mut madmapper, &mut show, &mut now, "le bouton", |s, _| s.current_scene == Some(2));
    let launches = show.happened().launches;
    madmapper.tell("/softlight/scene/3", &[0.0]);
    madmapper.tell("/softlight/downbeat", &[0.0]);
    play(&mut osc, &mut madmapper, &mut show, &mut now, 1.0);
    assert_eq!(show.happened().launches, launches);
    assert_eq!(osc.status().counts.applied, 1, "the bar line stays too");
}
