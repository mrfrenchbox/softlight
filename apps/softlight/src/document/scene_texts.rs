//! The scenes as text, kept from one look at the show to the next. Scenes
//! are nearly all of a big show's text, and between two looks (every two
//! seconds, `files.rs`) almost none of them changes: only those that did
//! are turned into text again, so looking stays well under a frame.
//!
//! Owned by `Files`, used by `document.rs` on the window's thread, under
//! the application's lock. Scenes are told apart by what they hold, at
//! their place in the list: any show can be given, no need to say when
//! another one is put in place.

use serde_json::value::{RawValue, to_raw_value};

use crate::model::Scene;

/// A scene as it was, and its text.
#[derive(Debug)]
struct Kept {
    scene: Scene,
    text: Box<RawValue>,
    /// The text was read back once: it can go to a file.
    checked: bool,
}

/// The texts of a show's scenes, by place.
#[derive(Debug, Default)]
pub struct SceneTexts {
    kept: Vec<Kept>,
}

impl SceneTexts {
    /// The text of each of `scenes`, in order.
    pub fn of(&mut self, scenes: &[Scene]) -> Result<Vec<&RawValue>, serde_json::Error> {
        self.refresh(scenes)?;
        Ok(self.kept.iter().map(|k| &*k.text).collect())
    }

    /// Checks that the text of each of `scenes` reads back as a scene (a
    /// value that is not a number does not).
    pub fn check(&mut self, scenes: &[Scene]) -> Result<(), serde_json::Error> {
        self.refresh(scenes)?;
        for kept in self.kept.iter_mut().filter(|k| !k.checked) {
            serde_json::from_str::<Scene>(kept.text.get())?;
            kept.checked = true;
        }
        Ok(())
    }

    /// Brings the texts up to date with `scenes`. A scene holding a value
    /// that is not a number equals nothing, itself included: never kept.
    fn refresh(&mut self, scenes: &[Scene]) -> Result<(), serde_json::Error> {
        self.kept.truncate(scenes.len());
        for (index, scene) in scenes.iter().enumerate() {
            if self.kept.get(index).is_some_and(|k| k.scene == *scene) {
                continue;
            }
            let fresh = Kept { scene: scene.clone(), text: to_raw_value(scene)?, checked: false };
            match self.kept.get_mut(index) {
                Some(slot) => *slot = fresh,
                None => self.kept.push(fresh),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{check, to_saved_text_with, to_text, to_text_with};
    use super::*;
    use crate::model::Show;
    use crate::state::{Setting, Value};

    #[test]
    fn the_text_is_the_same_as_made_afresh_whatever_happens_to_the_scenes() {
        let mut show = Show::demo(Path::new("x"), Path::new("x"));
        let mut texts = SceneTexts::default();
        let same = |show: &Show, texts: &mut SceneTexts| assert_eq!(to_text_with(show, &[], texts), to_text(show, &[]));
        same(&show, &mut texts);
        show.store_scene();
        same(&show, &mut texts);
        show.scenes[1].name = "Final".to_owned();
        show.scenes[0].state.set(Setting::FixtureIntensity(0), Value::Number(0.42));
        same(&show, &mut texts);
        show.scenes.swap(0, 2);
        same(&show, &mut texts);
        show.scenes.remove(0);
        same(&show, &mut texts);
        // Another show, with fewer scenes, then the first one again.
        same(&Show::empty(Path::new("x")), &mut texts);
        same(&show, &mut texts);
        assert_eq!(to_saved_text_with(&show, &[], &mut texts), to_text(&show, &[]));
    }

    #[test]
    fn only_a_scene_that_changed_is_turned_into_text_again() {
        let mut show = Show::demo(Path::new("x"), Path::new("x"));
        let mut texts = SceneTexts::default();
        let places = |texts: &mut SceneTexts, show: &Show| texts.of(&show.scenes).unwrap().iter().map(|t| t.get().as_ptr()).collect::<Vec<_>>();
        let before = places(&mut texts, &show);
        show.scenes[1].fade += 1.0;
        let after = places(&mut texts, &show);
        assert!(before.len() > 2 && before[0] == after[0] && before[2..] == after[2..]);
        assert_ne!(before[1], after[1]);
    }

    #[test]
    fn a_value_that_is_not_a_number_is_refused_each_time() {
        let mut show = Show::demo(Path::new("x"), Path::new("x"));
        let mut texts = SceneTexts::default();
        assert_eq!(check(&show, &[], &mut texts), Ok(()));
        let fade = std::mem::replace(&mut show.scenes[1].fade, f32::NAN);
        for _ in 0..2 {
            assert!(check(&show, &[], &mut texts).is_err());
            assert!(to_saved_text_with(&show, &[], &mut texts).is_err());
        }
        show.scenes[1].fade = fade;
        assert_eq!(check(&show, &[], &mut texts), Ok(()));
    }
}
