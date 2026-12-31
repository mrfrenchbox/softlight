//! Cameras, capture cards and sources of other programs (NDI, Spout,
//! Syphon) in the library: which one an entry shows
//! (`CameraInput`), what a surface shows once it is cut, and how a show file
//! keeps it. Data only: `assets/cameras.rs` reads them, `camera_ui.rs`
//! chooses them.
//!
//! A show holds a name to look for, on the computer it is opened on or on
//! its network, never what `ffmpeg` is told to open (`sl_video::live`) nor
//! an address.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sl_video::{LiveDevice, LiveStatus, LiveWay, WantedDevice};

use crate::media::{Category, Media, Params, Source};
use crate::model::Show;

/// The sizes offered, besides the one chosen by itself.
pub const SIZES: [(u32, u32); 3] = [(640, 480), (1280, 720), (1920, 1080)];

/// A camera or a capture card, as a library entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraInput {
    /// What is looked for on this computer; shared with what reads it.
    pub device: Arc<WantedDevice>,
    pub when_cut: WhenCut,
}

/// What a surface shows once a camera that gave pictures gives none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WhenCut {
    /// Its last picture stays, as it is.
    #[default]
    LastPicture,
    /// Nothing, as without a media: what is below shows.
    Nothing,
}

impl CameraInput {
    /// `device`, of this computer, at the size chosen by itself.
    #[must_use]
    pub fn of(device: &LiveDevice) -> Self {
        let wanted = WantedDevice { way: device.way, name: device.name.clone(), place: device.place.clone(), size: None };
        Self { device: Arc::new(wanted), when_cut: WhenCut::default() }
    }

    /// Its name in the place of a file's path, for what goes by path
    /// (`layers`).
    #[must_use]
    pub fn as_path(&self) -> &Path {
        Path::new(&self.device.name)
    }

    /// Whether it names `device`.
    #[must_use]
    pub fn is(&self, device: &LiveDevice) -> bool {
        self.device.way == device.way && self.device.name == device.name && self.device.place == device.place
    }
}

/// What the user calls a live input of that way.
#[must_use]
pub const fn kind(way: LiveWay) -> &'static str {
    match way {
        LiveWay::Plugged => "Caméra",
        LiveWay::Ndi => "Source NDI",
        LiveWay::Local => "Source d'un autre logiciel",
    }
}

/// What is wrong with a camera, in a few French words; `None` while it
/// starts or plays.
#[must_use]
pub fn trouble(status: &LiveStatus, way: LiveWay) -> Option<String> {
    match status {
        LiveStatus::Starting | LiveStatus::Playing => None,
        LiveStatus::Absent => Some(match way {
            LiveWay::Plugged => "pas branchée sur cet ordinateur".to_owned(),
            LiveWay::Ndi => "introuvable sur le réseau".to_owned(),
            LiveWay::Local => "aucun logiciel de cet ordinateur ne l'envoie".to_owned(),
        }),
        LiveStatus::Failed(why) => Some(why.clone()),
        LiveStatus::NoFfmpeg => Some("le programme ffmpeg est introuvable".to_owned()),
    }
}

/// A camera as a show file keeps it.
#[derive(Debug, Serialize, Deserialize)]
pub struct SavedCamera {
    name: String,
    /// A source of the network, not a device of the computer. A softlight
    /// older than NDI looks for a camera of that name, and finds none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ndi: bool,
    /// The picture of another program of the computer (Spout or Syphon,
    /// whichever it has), in the same way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    local: bool,
    #[serde(default)]
    place: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    size: Option<(u32, u32)>,
    #[serde(default)]
    when_cut: WhenCut,
}

impl From<&CameraInput> for SavedCamera {
    fn from(input: &CameraInput) -> Self {
        let WantedDevice { way, name, place, size } = input.device.as_ref().clone();
        Self { name, ndi: way == LiveWay::Ndi, local: way == LiveWay::Local, place, size, when_cut: input.when_cut }
    }
}

impl From<SavedCamera> for CameraInput {
    fn from(saved: SavedCamera) -> Self {
        // A size nobody could have chosen is left to the device.
        let size = saved.size.filter(|size| SIZES.contains(size));
        let way = match (saved.ndi, saved.local) {
            (true, _) => LiveWay::Ndi,
            (false, true) => LiveWay::Local,
            (false, false) => LiveWay::Plugged,
        };
        Self { device: Arc::new(WantedDevice { way, name: saved.name, place: saved.place, size }), when_cut: saved.when_cut }
    }
}

/// What the show file holds in the place of a file's path: a softlight
/// older than the cameras says that this file is missing, and opens the
/// rest of the show.
#[must_use]
pub fn stand_in(input: &CameraInput) -> PathBuf {
    PathBuf::from(format!("{} : {}", kind(input.device.way), input.device.name))
}

/// The library entry of a camera.
#[must_use]
pub fn media_of(name: &str, input: CameraInput) -> Media {
    Media { name: name.to_owned(), category: Category::Live, source: Source::Camera(input), defaults: Params::default() }
}

impl Media {
    /// The camera it shows, if it is one.
    #[must_use]
    pub const fn camera(&self) -> Option<&CameraInput> {
        match &self.source {
            Source::Camera(input) => Some(input),
            Source::Shader(_) | Source::File(_) | Source::Laser(_) => None,
        }
    }
}

impl Show {
    /// Puts `device` in the library, unless it is there already. Its
    /// entry.
    pub fn add_camera(&mut self, device: &LiveDevice) -> usize {
        let there = self.library.iter().position(|m| m.camera().is_some_and(|input| input.is(device)));
        there.unwrap_or_else(|| {
            self.library.push(media_of(&device.name, CameraInput::of(device)));
            self.library.len() - 1
        })
    }

    /// Changes the camera of library entry `media`: its device, its size,
    /// what it does when it is cut. An entry named after its device takes
    /// the name of the new one.
    pub fn set_camera(&mut self, media: usize, input: CameraInput) {
        let Some(entry) = self.library.get_mut(media) else { return };
        let Source::Camera(before) = &entry.source else { return };
        if entry.name == before.device.name {
            entry.name.clone_from(&input.device.name);
        }
        entry.source = Source::Camera(input);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_is_in_the_library_once() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let before = show.library.len();
        let camera = LiveDevice::made_up("Webcam", "1-4");
        assert_eq!([(); 2].map(|()| show.add_camera(&camera)), [before; 2]);
        assert_eq!(show.library.len(), before + 1);
        assert_eq!(show.add_camera(&LiveDevice::made_up("Webcam", "1-5")), before + 1, "another one of the same name");
    }

    #[test]
    fn an_entry_follows_the_name_of_its_device_unless_it_has_its_own() {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        let index = show.add_camera(&LiveDevice::made_up("Webcam", ""));
        let other = CameraInput::of(&LiveDevice::made_up("Carte HDMI", ""));
        show.set_camera(index, other.clone());
        assert_eq!(show.library[index].name, "Carte HDMI");
        show.library[index].name = "Scène de face".to_owned();
        show.set_camera(index, CameraInput::of(&LiveDevice::made_up("Webcam", "")));
        assert_eq!(show.library[index].name, "Scène de face");
        // Not a camera: nothing changes.
        show.set_camera(0, other);
        assert!(show.library[0].camera().is_none());
    }

    #[test]
    fn a_camera_comes_back_with_its_show_and_opens_nothing() {
        let materials = Path::new("pas-de-materiaux");
        let mut show = Show::empty(materials);
        let index = show.add_camera(&LiveDevice::made_up("Webcam", "1-4"));
        let device = WantedDevice { way: LiveWay::Plugged, name: "Webcam".into(), place: "1-4".into(), size: Some((1920, 1080)) };
        let input = CameraInput { device: Arc::new(device), when_cut: WhenCut::Nothing };
        show.set_camera(index, input.clone());
        show.library[index].name = "Scène de face".to_owned();
        let text = crate::document::to_text(&show, &[]).unwrap();
        let (opened, warnings) = crate::document::from_text(&text, materials, &[]).unwrap();
        let entry = &opened.library[index];
        assert_eq!((entry.camera(), entry.name.as_str(), entry.category), (Some(&input), "Scène de face", Category::Live));
        assert!(warnings.is_empty(), "{warnings:?}");
        // What a softlight older than the cameras reads of the same file.
        let mut older: serde_json::Value = serde_json::from_str(&text).unwrap();
        older["library"][index].as_object_mut().unwrap().remove("camera").unwrap();
        let (opened, warnings) = crate::document::from_text(&older.to_string(), materials, &[]).unwrap();
        assert_eq!((opened.library.len(), opened.library[index].name.as_str()), (show.library.len(), "Scène de face"));
        assert_eq!(warnings, ["média introuvable : Caméra : Webcam"]);
    }

    #[test]
    fn the_source_of_another_program_is_not_the_camera_of_the_same_name_and_comes_back() {
        let materials = Path::new("pas-de-materiaux");
        let mut show = Show::empty(materials);
        let name = "PC-REGIE (Scène)";
        let camera = show.add_camera(&LiveDevice::made_up(name, ""));
        let [source, near] = [LiveWay::Ndi, LiveWay::Local].map(|way| show.add_camera(&LiveDevice::shared(way, name.to_owned())));
        assert!(camera != source && source != near);
        let text = crate::document::to_text(&show, &[]).unwrap();
        assert_eq!(["\"ndi\"", "\"local\""].map(|key| text.matches(key).count()), [1, 1], "a camera's entry is written as before");
        let (opened, warnings) = crate::document::from_text(&text, materials, &[]).unwrap();
        assert_eq!([camera, source, near].map(|i| opened.library[i].camera().unwrap().device.way), [LiveWay::Plugged, LiveWay::Ndi, LiveWay::Local]);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(trouble(&LiveStatus::Absent, LiveWay::Ndi).unwrap(), "introuvable sur le réseau");
    }

    #[test]
    fn a_size_from_a_damaged_file_is_left_to_the_device() {
        let read = |text: &str| CameraInput::from(serde_json::from_str::<SavedCamera>(text).unwrap());
        assert_eq!(read(r#"{"name":"Webcam","size":[1920,1080]}"#).device.size, Some((1920, 1080)));
        let odd = read(r#"{"name":"Webcam","size":[4000000000,1]}"#);
        assert_eq!((odd.device.size, odd.when_cut), (None, WhenCut::LastPicture));
    }
}
