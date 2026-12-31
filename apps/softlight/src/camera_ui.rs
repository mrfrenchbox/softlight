//! Choosing a camera, a capture card or a source of another program (NDI,
//! Spout, Syphon): the « Ajouter une caméra » menu, in the Médias tab and in the media grid, and the inspector's settings of one
//! that is in the library (device, size, what shows once it is cut), with
//! how it is doing (`layers`).
//!
//! The devices of the computer and the sources of other programs are looked for
//! each time a list opens, on a thread of their own: they may take a second
//! or two to answer. What was found stays in egui's memory, for every list
//! (never saved).
//!
//! Drawn every frame it is shown, on the window's thread.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use egui::{RichText, Ui};
use egui_phosphor::regular as icon;
use sl_share::Way;
use sl_video::{LiveDevice, LiveStatus, LiveWay, WantedDevice};

use crate::assets::cameras::CameraState;
use crate::camera::{CameraInput, SIZES, WhenCut, kind, trouble};
use crate::layers::Layers;
use crate::media::Media;
use crate::model::Show;
use crate::theme;
use crate::threads::lock;
use crate::widgets::{LABEL_WIDTH, section_header};

const MENU_WIDTH: f32 = 300.0;
const LIST_WIDTH: f32 = 200.0;

/// The devices of this computer, as last looked for.
#[derive(Debug, Clone, Default)]
struct Devices(Arc<Mutex<Found>>);

#[derive(Debug, Clone, Default)]
struct Found {
    list: Vec<LiveDevice>,
    /// Why no source of that way can be seen.
    without: BTreeMap<Way, String>,
    /// A thread is looking.
    looking: bool,
}

impl Found {
    /// The devices of that way.
    fn by(&self, way: LiveWay) -> impl Iterator<Item = &LiveDevice> {
        self.list.iter().filter(move |device| device.way == way)
    }
}

impl Devices {
    fn of(ctx: &egui::Context) -> Self {
        ctx.data_mut(|data| data.get_temp_mut_or_default::<Self>(egui::Id::new("softlight-cameras")).clone())
    }

    fn found(&self) -> Found {
        lock(&self.0).clone()
    }

    /// Looks for them again, unless a thread is at it.
    fn look(&self, ctx: &egui::Context) {
        if std::mem::replace(&mut lock(&self.0).looking, true) {
            return;
        }
        let (found, ctx) = (Arc::clone(&self.0), ctx.clone());
        // Left to itself: it only reads a list, and ends.
        let started = std::thread::Builder::new().name("softlight caméras".to_owned()).spawn(move || {
            let mut list = sl_video::live_devices(crate::assets::ffmpeg());
            {
                // The cameras at once; the sources seen last time stay
                // until the other programs have answered.
                let mut found = lock(&found);
                list.extend(found.list.iter().filter(|device| device.way != LiveWay::Plugged).cloned());
                found.list.clone_from(&list);
            }
            ctx.request_repaint();
            list.retain(|device| device.way == LiveWay::Plugged);
            let mut without = BTreeMap::new();
            for way in Way::ALL.into_iter().filter(|way| way.exists_here()) {
                match way.sources() {
                    Ok(names) => list.extend(names.into_iter().map(|name| LiveDevice::shared(way.live(), name))),
                    Err(why) => drop(without.insert(way, why)),
                }
            }
            *lock(&found) = Found { list, without, looking: false };
            ctx.request_repaint();
        });
        if started.is_err() {
            lock(&self.0).looking = false;
        }
    }
}

/// How a device is named in a list: with its place when another one has the
/// same name.
fn name_in(device: &LiveDevice, list: &[LiveDevice]) -> String {
    let same = list.iter().filter(|d| d.name == device.name).count();
    if same > 1 && !device.place.is_empty() { format!("{} ({})", device.name, device.place) } else { device.name.clone() }
}

/// The sources of other programs, or why there are none, under the cameras
/// of a list; `line` draws one.
fn shared(ui: &mut Ui, found: &Found, ways: &[Way], mut line: impl FnMut(&mut Ui, &LiveDevice)) {
    for way in ways {
        shared_by(ui, found, *way, &mut line);
    }
}

/// The ways this computer has.
fn ways_here() -> Vec<Way> {
    Way::ALL.into_iter().filter(|way| way.exists_here()).collect()
}

fn shared_by(ui: &mut Ui, found: &Found, way: Way, line: &mut impl FnMut(&mut Ui, &LiveDevice)) {
    ui.separator();
    let title = match way {
        Way::Ndi => "Sur le réseau (NDI)".to_owned(),
        Way::Local => format!("Un autre logiciel de cet ordinateur ({})", way.name()),
    };
    ui.label(RichText::new(title).small().color(theme::TEXT_MUTED));
    found.by(way.live()).for_each(|device| line(ui, device));
    if found.by(way.live()).next().is_none() {
        let text = match found.without.get(&way) {
            _ if found.looking => "Recherche des sources…".to_owned(),
            Some(why) => format!("{why}."),
            None => "Aucune source trouvée. Lance-la, puis rouvre cette liste.".to_owned(),
        };
        ui.label(RichText::new(text).color(theme::TEXT_FAINT));
    }
}

/// What a list says when it has no device to show.
fn nothing_found(ui: &mut Ui, looking: bool) {
    let text = if crate::assets::ffmpeg_missing() {
        "Le programme ffmpeg est introuvable : softlight en a besoin pour lire une caméra."
    } else if looking {
        "Recherche des caméras…"
    } else {
        "Aucune caméra trouvée. Branche-la, puis rouvre cette liste."
    };
    ui.label(RichText::new(text).color(theme::TEXT_MUTED));
}

/// The menu that puts a camera of this computer in the library; the entry
/// chosen.
pub fn add_menu(ui: &mut Ui, show: &mut Show) -> Option<usize> {
    let devices = Devices::of(ui.ctx());
    let mut chosen = None;
    let menu = ui.menu_button(format!("{}  Ajouter une caméra", icon::PLUS), |ui| {
        ui.set_width(MENU_WIDTH);
        let found = devices.found();
        for device in found.by(LiveWay::Plugged) {
            if ui.button(format!("{}  {}", icon::VIDEO_CAMERA, name_in(device, &found.list))).clicked() {
                chosen = Some(show.add_camera(device));
            }
        }
        if found.by(LiveWay::Plugged).next().is_none() {
            nothing_found(ui, found.looking);
        }
        ui.label(RichText::new("Webcam, carte de capture (HDMI, SDI), caméra virtuelle d'un téléphone ou d'un autre logiciel (OBS…).").small().color(theme::TEXT_FAINT));
        shared(ui, &found, &ways_here(), |ui, device| {
            if ui.button(format!("{}  {}", icon::BROADCAST, device.name)).clicked() {
                chosen = Some(show.add_camera(device));
            }
        });
    });
    if menu.response.on_hover_text("Met une caméra, ou l'image d'un autre logiciel, dans la médiathèque").clicked() {
        devices.look(ui.ctx());
    }
    chosen
}

/// The settings of a camera of the library, in its inspector.
pub fn camera_section(ui: &mut Ui, show: &mut Show, media: usize, layers: &Layers) {
    let Some(input) = show.library.get(media).and_then(Media::camera).cloned() else { return };
    section_header(ui, kind(input.device.way), None);
    let chosen = settings(ui, &input, layers.camera_state(&input));
    if chosen != input {
        show.set_camera(media, chosen);
    }
}

/// How the camera is doing, then its settings as changed.
fn settings(ui: &mut Ui, input: &CameraInput, state: Option<&CameraState>) -> CameraInput {
    state_line(ui, input.device.way, state);
    let device = device_row(ui, &input.device);
    // A source of another program is taken as it is sent.
    let device = if device.way == LiveWay::Plugged { size_row(ui, &device) } else { device };
    let when_cut = cut_row(ui, input.when_cut);
    ui.label(RichText::new("Allumée tant qu'elle se voit, ici ou sur une surface, et gardée prête tant que « Vidéo » est envoyée. Son son n'est pas repris.").small().color(theme::TEXT_FAINT));
    CameraInput { device, when_cut }
}

fn state_line(ui: &mut Ui, way: LiveWay, state: Option<&CameraState>) {
    let starting = if way == LiveWay::Plugged { "Démarrage de la caméra…" } else { "Recherche de la source…" };
    let (text, color) = match state {
        Some(CameraState { status: LiveStatus::Playing, rate, size }) => {
            let size = size.map_or_else(String::new, |(w, h)| format!("{w} × {h} · "));
            (format!("{}  En direct · {size}{rate:.0} img/s", icon::VIDEO_CAMERA), theme::OK)
        }
        Some(state) => match trouble(&state.status, way) {
            Some(why) => (format!("{}  Pas d'image : {why}. softlight réessaie tout seul.", icon::WARNING), theme::DANGER),
            None => (starting.to_owned(), theme::TEXT_MUTED),
        },
        None => (starting.to_owned(), theme::TEXT_MUTED),
    };
    ui.label(RichText::new(text).color(color));
}

/// A label, then what `controls` draws on the same line.
fn row(ui: &mut Ui, label: &str, controls: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([LABEL_WIDTH, theme::ROW_HEIGHT], egui::Label::new(RichText::new(label).color(theme::TEXT_MUTED)));
        controls(ui);
    });
}

/// The device, among those of this computer and what other programs send.
fn device_row(ui: &mut Ui, now: &Arc<WantedDevice>) -> Arc<WantedDevice> {
    let devices = Devices::of(ui.ctx());
    let mut chosen = Arc::clone(now);
    row(ui, "Appareil", |ui| {
        let list = egui::ComboBox::from_id_salt("caméra-appareil").width(LIST_WIDTH).selected_text(&now.name).truncate().show_ui(ui, |ui| {
            let found = devices.found();
            let mut line = |ui: &mut Ui, device: &LiveDevice| {
                let current = device.way == now.way && device.name == now.name && device.place == now.place;
                if ui.selectable_label(current, name_in(device, &found.list)).clicked() && !current {
                    chosen = Arc::new(WantedDevice { way: device.way, name: device.name.clone(), place: device.place.clone(), size: now.size });
                }
            };
            found.by(LiveWay::Plugged).for_each(|device| line(ui, device));
            if found.by(LiveWay::Plugged).next().is_none() {
                nothing_found(ui, found.looking);
            }
            shared(ui, &found, &ways_here(), line);
        });
        if list.response.on_hover_text("La caméra, ou l'image d'un autre logiciel, que cette entrée montre").clicked() {
            devices.look(ui.ctx());
        }
    });
    chosen
}

/// The size asked of the device.
fn size_row(ui: &mut Ui, now: &Arc<WantedDevice>) -> Arc<WantedDevice> {
    let label = |size: Option<(u32, u32)>| size.map_or_else(|| "Automatique (1280 × 720)".to_owned(), |(w, h)| format!("{w} × {h}"));
    let mut size = now.size;
    row(ui, "Taille", |ui| {
        let list = egui::ComboBox::from_id_salt("caméra-taille").width(LIST_WIDTH).selected_text(label(size)).show_ui(ui, |ui| {
            for value in std::iter::once(None).chain(SIZES.map(Some)) {
                ui.selectable_value(&mut size, value, label(value));
            }
        });
        list.response.on_hover_text("Une caméra qui n'a pas cette taille donne la plus proche");
    });
    if size == now.size { Arc::clone(now) } else { Arc::new(WantedDevice { size, ..now.as_ref().clone() }) }
}

/// What shows once it is cut.
fn cut_row(ui: &mut Ui, now: WhenCut) -> WhenCut {
    let label = |choice: WhenCut| match choice {
        WhenCut::LastPicture => "Garder la dernière image",
        WhenCut::Nothing => "Ne rien montrer",
    };
    let mut chosen = now;
    row(ui, "Si elle se coupe", |ui| {
        egui::ComboBox::from_id_salt("caméra-coupée").width(LIST_WIDTH).selected_text(label(now)).show_ui(ui, |ui| {
            for value in [WhenCut::LastPicture, WhenCut::Nothing] {
                ui.selectable_value(&mut chosen, value, label(value));
            }
        });
    });
    chosen
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use egui::{Event, PointerButton, Pos2, Rect, Vec2};

    use super::*;

    /// The devices found, with no thread to look for others.
    fn found(ctx: &egui::Context, list: &[(&str, &str)]) {
        let list = list.iter().map(|(name, place)| LiveDevice::made_up(name, place)).collect();
        *lock(&Devices::of(ctx).0) = Found { list, without: BTreeMap::new(), looking: true };
    }

    fn press(at: Pos2, pressed: bool) -> Vec<Event> {
        vec![Event::PointerMoved(at), Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]
    }

    /// Where a text is drawn.
    fn place_of(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
        fn find(shape: &egui::Shape, text: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| find(s, text)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|s| find(&s.shape, text))
    }

    /// Draws `ui` for a few frames, then clicks on each of `texts` in turn.
    fn click_on(ctx: &egui::Context, texts: &[&str], mut draw: impl FnMut(&mut Ui)) {
        let mut time = 0.0;
        let mut frame = |events: Vec<Event>| {
            time += 0.05;
            let input = egui::RawInput { time: Some(time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 500.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, &mut draw);
            output.textures_delta.clear();
            output
        };
        for text in texts {
            frame(Vec::new());
            let at = place_of(&frame(Vec::new()), text).unwrap_or_else(|| panic!("« {text} » not drawn"));
            frame(press(at, true));
            frame(press(at, false));
            frame(Vec::new());
        }
    }

    #[test]
    fn a_camera_chosen_in_the_menu_joins_the_library() {
        let ctx = egui::Context::default();
        found(&ctx, &[("Webcam", ""), ("Carte HDMI", "")]);
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let before = show.library.len();
        let mut chosen = None;
        click_on(&ctx, &["Ajouter une caméra", "Carte HDMI"], |ui| chosen = add_menu(ui, &mut show).or(chosen));
        assert_eq!(chosen, Some(before));
        assert_eq!(show.library[before].camera().unwrap().device.name, "Carte HDMI");
    }

    #[test]
    fn the_settings_change_the_camera_asked_for() {
        let ctx = egui::Context::default();
        found(&ctx, &[("Webcam", ""), ("Carte HDMI", "3-1")]);
        let mut input = CameraInput::of(&LiveDevice::made_up("Webcam", ""));
        click_on(&ctx, &["Automatique", "1920 × 1080", "Garder", "Ne rien montrer", "Webcam", "Carte HDMI"], |ui| input = settings(ui, &input, None));
        let wanted = WantedDevice { way: LiveWay::Plugged, name: "Carte HDMI".into(), place: "3-1".into(), size: Some((1920, 1080)) };
        assert_eq!(input, CameraInput { device: Arc::new(wanted), when_cut: WhenCut::Nothing });
    }

    #[test]
    fn a_source_of_the_network_joins_the_library_from_the_same_menu() {
        let ctx = egui::Context::default();
        found(&ctx, &[("Webcam", "")]);
        lock(&Devices::of(&ctx).0).list.push(LiveDevice::shared(LiveWay::Ndi, "PC-REGIE (Scène)".into()));
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let mut chosen = None;
        click_on(&ctx, &["Ajouter une caméra", "PC-REGIE"], |ui| chosen = add_menu(ui, &mut show).or(chosen));
        let device = &show.library[chosen.unwrap()].camera().unwrap().device;
        assert_eq!((device.way, device.name.as_str()), (LiveWay::Ndi, "PC-REGIE (Scène)"));
    }

    #[test]
    fn two_devices_of_the_same_name_are_told_apart() {
        let list = [LiveDevice::made_up("Webcam", "3-1"), LiveDevice::made_up("Webcam", "3-2"), LiveDevice::made_up("Carte", "4-1")];
        assert_eq!([0, 1, 2].map(|i| name_in(&list[i], &list)), ["Webcam (3-1)", "Webcam (3-2)", "Carte"]);
    }

    #[test]
    fn images_of_the_camera_menu_and_its_settings() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let at = Pos2::new(60.0, 22.0);
        for (name, sources, no_ndi) in [("camera-menu", vec!["PC-REGIE (Scène)"], None), ("camera-menu-sans-ndi", vec![], Some("NDI n'est pas installé sur cet ordinateur (ndi.video)"))] {
            crate::off_screen::picture(name, Vec2::new(360.0, 260.0), &[press(at, true), press(at, false)], |ui| {
                found(ui.ctx(), &[("Webcam C920", "3-1"), ("Webcam C920", "3-2"), ("USB Video (carte HDMI)", "4-1")]);
                {
                    let devices = Devices::of(ui.ctx());
                    let mut found = lock(&devices.0);
                    found.list.extend(sources.iter().map(|name| LiveDevice::shared(LiveWay::Ndi, (*name).to_owned())));
                    found.without.extend(no_ndi.map(|why| (Way::Ndi, why.to_owned())));
                    found.looking = false;
                }
                add_menu(ui, &mut show);
            });
        }
        let input = CameraInput::of(&LiveDevice::made_up("Webcam C920", "3-1"));
        let state = |status, size| CameraState { status, rate: 29.8, size };
        for (name, state) in [
            ("camera-en-direct", state(LiveStatus::Playing, Some((1280, 720)))),
            ("camera-absente", state(LiveStatus::Absent, None)),
            ("camera-occupee", state(LiveStatus::Failed("la caméra est déjà utilisée par un autre programme".into()), None)),
        ] {
            crate::off_screen::picture(name, Vec2::new(360.0, 200.0), &[], |ui| {
                settings(ui, &input, Some(&state));
            });
        }
        let source = CameraInput::of(&LiveDevice::shared(LiveWay::Ndi, "PC-REGIE (Scène)".into()));
        crate::off_screen::picture("ndi-absent", Vec2::new(360.0, 200.0), &[], |ui| {
            settings(ui, &source, Some(&state(LiveStatus::Absent, None)));
        });
    }
}
