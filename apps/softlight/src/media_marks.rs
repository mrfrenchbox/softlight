//! The favourite media and the last ones played, for the grid that chooses
//! a media (`media_grid`). Decided with the user on 24 December 2026: they
//! belong to this computer, not to the show, so the same favourites are
//! found in every show.
//!
//! `Show::media_marks` holds them while softlight runs; `DesignApp` takes
//! them from the preferences at launch and for every show put in place, and
//! gives them back when they change (`Files::remember_media_marks`), on the
//! window's thread.
//!
//! A media is marked by a text that stays true in another show, whatever
//! its place in the library: an image or a video by its path, a material by
//! its file name (as shows find them again) and its own name, which tells a
//! variant from the material it was made from.

use crate::media::{Media, Origin, Source};

/// How many media « Récents » keeps.
const RECENT: usize = 24;

/// The marks of this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaMarks {
    /// The favourites, the first chosen first.
    pub favourites: Vec<String>,
    /// The last ones played, the latest first.
    pub recent: Vec<String>,
}

impl MediaMarks {
    /// The marks read from a preferences file: each media once, no more
    /// recent ones than are kept.
    #[must_use]
    pub fn read(favourites: Vec<String>, recent: Vec<String>) -> Self {
        let mut recent = once_each(recent);
        recent.truncate(RECENT);
        Self { favourites: once_each(favourites), recent }
    }

    /// Whether a media is a favourite.
    #[must_use]
    pub fn is_favourite(&self, media: &Media) -> bool {
        self.favourites.contains(&key(media))
    }

    /// Makes a media a favourite, or no longer one.
    pub fn toggle_favourite(&mut self, media: &Media) {
        let key = key(media);
        if self.favourites.contains(&key) {
            self.favourites.retain(|k| *k != key);
        } else {
            self.favourites.push(key);
        }
    }

    /// Notes that a media was just played by hand.
    pub fn note_played(&mut self, media: &Media) {
        let key = key(media);
        if self.recent.first() == Some(&key) {
            return;
        }
        self.recent.retain(|k| *k != key);
        self.recent.insert(0, key);
        self.recent.truncate(RECENT);
    }

    /// The last ones played that are in this library, by index, the latest
    /// first.
    #[must_use]
    pub fn recent_in(&self, library: &[Media]) -> Vec<usize> {
        let keys: Vec<String> = library.iter().map(key).collect();
        self.recent.iter().filter_map(|recent| keys.iter().position(|k| k == recent)).collect()
    }
}

/// The text a media is marked by.
fn key(media: &Media) -> String {
    match &media.source {
        Source::File(path) => format!("fichier:{}", path.to_string_lossy()),
        Source::Camera(input) => format!("camera:{}|{}", input.device.name, media.name),
        Source::Laser(laser) => format!("laser:{:?}", laser.drawing),
        Source::Shader(shader) => match &shader.origin {
            Origin::BuiltIn(name) => format!("integre:{name}|{}", media.name),
            Origin::File(path) => format!("materiau:{}|{}", path.file_name().unwrap_or_default().to_string_lossy(), media.name),
        },
    }
}

/// `keys` without those already seen before in it.
fn once_each(keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.into_iter().filter(|k| seen.insert(k.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn file(path: &str) -> Media {
        crate::media::from_file(Path::new(path)).unwrap()
    }

    #[test]
    fn a_favourite_is_found_again_in_another_library_and_can_be_taken_out() {
        let mut marks = MediaMarks::default();
        marks.toggle_favourite(&file("/v/Totem.mp4"));
        assert!(marks.is_favourite(&file("/v/Totem.mp4")));
        assert!(!marks.is_favourite(&file("/autre/Totem.mp4")), "another file of the same name");
        marks.toggle_favourite(&file("/v/Totem.mp4"));
        assert_eq!(marks, MediaMarks::default());
    }

    #[test]
    fn a_variant_is_marked_apart_from_its_material() {
        let library = crate::media::built_in_library(Path::new("pas-de-materiaux"));
        let variant = Media { name: format!("{} (variante)", library[0].name), ..library[0].clone() };
        let mut marks = MediaMarks::default();
        marks.toggle_favourite(&variant);
        assert!(marks.is_favourite(&variant) && !marks.is_favourite(&library[0]));
    }

    #[test]
    fn the_last_played_comes_first_once_and_the_oldest_are_forgotten() {
        let library: Vec<Media> = (0..30).map(|i| file(&format!("/v/{i}.mp4"))).collect();
        let mut marks = MediaMarks::default();
        for media in &library {
            marks.note_played(media);
        }
        marks.note_played(&library[20]);
        let recent = marks.recent_in(&library);
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[..3], [20, 29, 28]);
        assert_eq!(recent.iter().filter(|i| **i == 20).count(), 1);
        assert_eq!(marks.recent_in(&library[..10]), [9, 8, 7, 6], "only those of this library");
    }

    #[test]
    fn what_a_preferences_file_holds_is_brought_back_in_order() {
        let many: Vec<String> = (0..50).map(|i| i.to_string()).collect();
        let marks = MediaMarks::read(vec!["a".into(), "a".into(), "b".into()], many);
        assert_eq!(marks.favourites, ["a", "b"]);
        assert_eq!(marks.recent.len(), RECENT);
    }
}
