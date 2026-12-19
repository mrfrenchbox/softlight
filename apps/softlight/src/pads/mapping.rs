//! What each part of a gamepad does (`PadMap`): one map for every pad,
//! saved with the show's controller assignments (`MidiMap::pads`, written
//! only when it differs from the « Lyres » preset, so older shows open and
//! save unchanged), with the pads switched off by name.
//!
//! The « Lyres » preset: the left stick turns the selected heads (pan and
//! tilt, at a speed that follows the push), the right stick finely; L2 and
//! R2 lower and raise their intensity (their zoom while Create is held);
//! the arrows step through colours (left, right) and gobos (up, down);
//! cross is Go, circle a Flash of the selection, square the blackout,
//! triangle the tap tempo; L1 and R1 the previous and next group (fixture
//! by fixture while Create is held); Options is « Revenir à la scène ». A
//! setting of the inspector can also be learnt onto a button or a trigger
//! (`PadAction::Target`).
//!
//! Read leniently (`PadMap::read`): an entry this softlight cannot read is
//! left out with a warning. Changed on the window's thread (the Interfaces
//! view) and by the tick (a learn), under the application's lock.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sl_gamepad::Button;

use crate::midi::MidiTarget;

/// The most entries read from a show file.
const MAX_ENTRIES: usize = 64;

/// A part of a pad that can be given something to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadInput {
    /// A button (L2 and R2 are given as triggers instead).
    Button(Button),
    LeftStick,
    RightStick,
    /// The left trigger's depth.
    L2,
    /// The right trigger's depth.
    R2,
}

impl PadInput {
    /// Every input, in the order the Interfaces view lists them.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let sticks = [Self::LeftStick, Self::RightStick, Self::L2, Self::R2];
        sticks.into_iter().chain(Button::ALL.into_iter().filter(|b| !matches!(b, Button::L2 | Button::R2)).map(Self::Button)).collect()
    }

    /// Its name (French).
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Button(b) => b.label().to_owned(),
            Self::LeftStick => "Stick gauche".to_owned(),
            Self::RightStick => "Stick droit".to_owned(),
            Self::L2 => "Gâchette L2 · LT".to_owned(),
            Self::R2 => "Gâchette R2 · RT".to_owned(),
        }
    }

    /// Whether it is a stick, a trigger or a button.
    #[must_use]
    pub const fn is_stick(self) -> bool {
        matches!(self, Self::LeftStick | Self::RightStick)
    }

    #[must_use]
    pub const fn is_trigger(self) -> bool {
        matches!(self, Self::L2 | Self::R2)
    }
}

/// What an input does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PadAction {
    /// Nothing.
    Nothing,
    /// A stick: pan and tilt of the selection, speed following the push.
    PanTilt,
    /// The same, ten times finer.
    PanTiltFine,
    /// A trigger: the selection's intensity down (its zoom with the
    /// modifier held), faster the deeper it is pressed.
    IntensityDown,
    /// The same, up.
    IntensityUp,
    /// The previous or next colour of each selected fixture: its colour
    /// wheel's named slots, else the inspector's swatches.
    ColorPrevious,
    ColorNext,
    /// The previous or next gobo (named slots of the gobo wheel).
    GoboPrevious,
    GoboNext,
    /// Go: the next scene.
    Go,
    /// The previous scene.
    ScenePrevious,
    /// The selection at full while held.
    Flash,
    /// The blackout, on and off.
    Blackout,
    /// Tap tempo.
    Tap,
    /// The previous or next group (one fixture of it with the modifier).
    SelectPrevious,
    SelectNext,
    /// « Revenir à la scène » for the selection.
    Revert,
    /// Held, it changes what the triggers and L1/R1 do.
    Modifier,
    /// A setting learnt from the inspector (« Assigner »).
    Target(MidiTarget),
}

impl PadAction {
    /// The actions offered in the Interfaces view for `input`.
    #[must_use]
    pub fn choices(input: PadInput) -> Vec<Self> {
        use PadAction as A;
        if input.is_stick() {
            return vec![A::Nothing, A::PanTilt, A::PanTiltFine];
        }
        if input.is_trigger() {
            return vec![A::Nothing, A::IntensityDown, A::IntensityUp];
        }
        let buttons = [A::Go, A::ScenePrevious, A::Flash, A::Blackout, A::Tap, A::ColorPrevious, A::ColorNext, A::GoboPrevious, A::GoboNext, A::SelectPrevious, A::SelectNext, A::Revert, A::Modifier];
        std::iter::once(A::Nothing).chain(buttons).collect()
    }

    /// Its name (French); a learnt setting is named by `label_of`.
    #[must_use]
    pub fn label(&self, label_of: impl Fn(&MidiTarget) -> String) -> String {
        match self {
            Self::Nothing => "Rien".to_owned(),
            Self::PanTilt => "Pan / tilt de la sélection".to_owned(),
            Self::PanTiltFine => "Pan / tilt fin".to_owned(),
            Self::IntensityDown => "Intensité − (zoom − avec Maj)".to_owned(),
            Self::IntensityUp => "Intensité + (zoom + avec Maj)".to_owned(),
            Self::ColorPrevious => "Couleur précédente".to_owned(),
            Self::ColorNext => "Couleur suivante".to_owned(),
            Self::GoboPrevious => "Gobo précédent".to_owned(),
            Self::GoboNext => "Gobo suivant".to_owned(),
            Self::Go => "Go (scène suivante)".to_owned(),
            Self::ScenePrevious => "Scène précédente".to_owned(),
            Self::Flash => "Flash de la sélection".to_owned(),
            Self::Blackout => "Noir (marche / arrêt)".to_owned(),
            Self::Tap => "Tap tempo".to_owned(),
            Self::SelectPrevious => "Groupe précédent (projecteur avec Maj)".to_owned(),
            Self::SelectNext => "Groupe suivant (projecteur avec Maj)".to_owned(),
            Self::Revert => "Revenir à la scène".to_owned(),
            Self::Modifier => "Maj (tenir)".to_owned(),
            Self::Target(target) => format!("« {} »", label_of(target)),
        }
    }
}

/// One input and what it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub input: PadInput,
    pub action: PadAction,
}

/// What every pad does, and the pads switched off (see the module's
/// header).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PadMap {
    /// Every input's action, in `PadInput::all` order.
    pub bindings: Vec<Binding>,
    /// The pads switched off, by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

impl Default for PadMap {
    fn default() -> Self {
        Self::preset()
    }
}

/// The preset's name.
pub const PRESET: &str = "Lyres";

impl PadMap {
    /// The « Lyres » preset (see the module's header).
    #[must_use]
    pub fn preset() -> Self {
        use PadAction as A;
        let action = |input: PadInput| match input {
            PadInput::LeftStick => A::PanTilt,
            PadInput::RightStick => A::PanTiltFine,
            PadInput::L2 => A::IntensityDown,
            PadInput::R2 => A::IntensityUp,
            PadInput::Button(b) => match b {
                Button::DpadLeft => A::ColorPrevious,
                Button::DpadRight => A::ColorNext,
                Button::DpadUp => A::GoboPrevious,
                Button::DpadDown => A::GoboNext,
                Button::South => A::Go,
                Button::East => A::Flash,
                Button::West => A::ScenePrevious,
                Button::North => A::Tap,
                Button::L1 => A::SelectPrevious,
                Button::R1 => A::SelectNext,
                Button::Start => A::Revert,
                Button::Home => A::Blackout,
                Button::Select => A::Modifier,
                _ => A::Nothing,
            },
        };
        Self { bindings: PadInput::all().into_iter().map(|input| Binding { input, action: action(input) }).collect(), off: Vec::new() }
    }

    /// Whether it is the preset, nothing switched off: then the show file
    /// need not hold it.
    #[must_use]
    pub fn is_preset(&self) -> bool {
        *self == Self::preset()
    }

    /// The preset's name, marked when changed.
    #[must_use]
    pub fn name(&self) -> String {
        if self.bindings == Self::preset().bindings { PRESET.to_owned() } else { format!("{PRESET} (modifié)") }
    }

    /// What `input` does.
    #[must_use]
    pub fn action(&self, input: PadInput) -> &PadAction {
        self.bindings.iter().find(|b| b.input == input).map_or(&PadAction::Nothing, |b| &b.action)
    }

    /// Gives `input` something to do.
    pub fn set(&mut self, input: PadInput, action: PadAction) {
        match self.bindings.iter_mut().find(|b| b.input == input) {
            Some(binding) => binding.action = action,
            None => self.bindings.push(Binding { input, action }),
        }
    }

    /// The input a learnt setting is on, if any.
    #[must_use]
    pub fn input_of(&self, key: &str) -> Option<PadInput> {
        self.bindings.iter().find(|b| matches!(&b.action, PadAction::Target(t) if t.key == key)).map(|b| b.input)
    }

    /// Whether the pad called `name` is used.
    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        !self.off.iter().any(|n| n == name)
    }

    /// Switches the pad called `name` on or off.
    pub fn set_on(&mut self, name: &str, on: bool) {
        self.off.retain(|n| n != name);
        if !on {
            self.off.push(name.to_owned());
        }
    }

    /// Learnt settings follow what they name (`retarget` gives the new
    /// target, `None` when it went: the input then does nothing).
    pub fn retarget(&mut self, retarget: impl Fn(&MidiTarget) -> Option<MidiTarget>) {
        for binding in &mut self.bindings {
            if let PadAction::Target(target) = &binding.action {
                binding.action = retarget(target).map_or(PadAction::Nothing, PadAction::Target);
            }
        }
    }

    /// A map read from a saved show (`None`: the preset); what cannot be
    /// read is left out, with a warning.
    #[must_use]
    pub fn read(saved: Option<Value>, warnings: &mut Vec<String>) -> Self {
        let mut map = Self::preset();
        let Some(saved) = saved else { return map };
        let Value::Object(mut fields) = saved else {
            warnings.push("assignations des manettes illisibles : préréglage « Lyres » repris".to_owned());
            return map;
        };
        let mut unreadable = 0;
        if let Some(Value::Array(entries)) = fields.remove("bindings") {
            unreadable += entries.len().saturating_sub(MAX_ENTRIES);
            for entry in entries.into_iter().take(MAX_ENTRIES) {
                match serde_json::from_value::<Binding>(entry) {
                    Ok(binding) => map.set(binding.input, binding.action),
                    Err(_) => unreadable += 1,
                }
            }
        }
        if let Some(Value::Array(names)) = fields.remove("off") {
            map.off = names.into_iter().take(MAX_ENTRIES).filter_map(|n| n.as_str().map(str::to_owned)).collect();
        }
        if unreadable > 0 {
            warnings.push(format!("{unreadable} assignation(s) de manette illisible(s) : ignorée(s)"));
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lyres_preset_is_the_one_asked_for() {
        let map = PadMap::preset();
        assert_eq!(map.action(PadInput::LeftStick), &PadAction::PanTilt);
        assert_eq!(map.action(PadInput::RightStick), &PadAction::PanTiltFine);
        assert_eq!(map.action(PadInput::L2), &PadAction::IntensityDown);
        assert_eq!(map.action(PadInput::R2), &PadAction::IntensityUp);
        let button = |b| map.action(PadInput::Button(b)).clone();
        assert_eq!([button(Button::DpadLeft), button(Button::DpadRight)], [PadAction::ColorPrevious, PadAction::ColorNext]);
        assert_eq!([button(Button::DpadUp), button(Button::DpadDown)], [PadAction::GoboPrevious, PadAction::GoboNext]);
        assert_eq!([button(Button::South), button(Button::East), button(Button::West), button(Button::North)], [PadAction::Go, PadAction::Flash, PadAction::ScenePrevious, PadAction::Tap]);
        assert_eq!([button(Button::L1), button(Button::R1), button(Button::Start)], [PadAction::SelectPrevious, PadAction::SelectNext, PadAction::Revert]);
        assert_eq!(button(Button::Select), PadAction::Modifier);
        assert_eq!(button(Button::Home), PadAction::Blackout);
        assert!(map.is_preset());
        assert_eq!(map.name(), "Lyres");
    }

    #[test]
    fn only_a_changed_map_is_written_and_it_reads_back() {
        let mut map = PadMap::preset();
        map.set(PadInput::Button(Button::Home), PadAction::Nothing);
        map.set_on("Xbox Controller", false);
        assert!(!map.is_preset() && !map.is_on("Xbox Controller") && map.is_on("DualSense"));
        assert_eq!(map.name(), "Lyres (modifié)");
        let text = serde_json::to_value(&map).unwrap();
        let mut warnings = Vec::new();
        assert_eq!(PadMap::read(Some(text), &mut warnings), map);
        assert!(warnings.is_empty());
        assert_eq!(PadMap::read(None, &mut warnings), PadMap::preset());
    }

    #[test]
    fn what_cannot_be_read_is_left_out_with_a_warning() {
        let mut warnings = Vec::new();
        let saved = serde_json::json!({ "bindings": [{ "input": "LeftStick", "action": "PanTiltFine" }, { "input": "Rien", "action": "Go" }, 7], "off": ["A", 3] });
        let map = PadMap::read(Some(saved), &mut warnings);
        assert_eq!(map.action(PadInput::LeftStick), &PadAction::PanTiltFine);
        assert_eq!(map.action(PadInput::RightStick), &PadAction::PanTiltFine, "the rest from the preset");
        assert_eq!(map.off, vec!["A".to_owned()]);
        assert_eq!(warnings, vec!["2 assignation(s) de manette illisible(s) : ignorée(s)".to_owned()]);
        let mut warnings = Vec::new();
        assert!(PadMap::read(Some(serde_json::json!("non")), &mut warnings).is_preset());
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn a_learnt_setting_follows_what_it_names_or_goes() {
        let mut map = PadMap::preset();
        map.set(PadInput::Button(Button::Home), PadAction::Target(MidiTarget::scene(3)));
        assert_eq!(map.input_of("scene:3"), Some(PadInput::Button(Button::Home)));
        map.retarget(|t| Some(t.clone().with(crate::midi::Drives::Scene(2))));
        assert_eq!(map.input_of("scene:2"), Some(PadInput::Button(Button::Home)));
        map.retarget(|_| None);
        assert_eq!(map.action(PadInput::Button(Button::Home)), &PadAction::Nothing);
    }

    #[test]
    fn sticks_triggers_and_buttons_are_offered_what_fits_them() {
        assert!(PadAction::choices(PadInput::LeftStick).contains(&PadAction::PanTilt));
        assert!(!PadAction::choices(PadInput::L2).contains(&PadAction::Go));
        assert!(PadAction::choices(PadInput::Button(Button::Home)).contains(&PadAction::Blackout));
        assert!(!PadAction::choices(PadInput::Button(Button::Home)).contains(&PadAction::PanTilt));
        assert_eq!(PadInput::all().len(), 4 + 17);
    }
}
