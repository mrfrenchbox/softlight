//! The models present in a fixture tab (Lyres or Fixes), for the list's
//! filter chips and headings, « Sélectionner les N », the plan's
//! right-click « Sélectionner les MAC Aura XB (24) », the palette, and the
//! name of a block made from a selection. A model is a real type (maker,
//! model and mode, from `Show::real_types`): one per mode when a model is
//! patched in two modes, since their settings differ. Fixtures with no
//! readable type are grouped by their saved profile (« Spot (hors patch) »).
//!
//! The inspector's header also names the models of a mixed selection
//! (« MegaPointe × 16 · MAC Aura XB × 24 », `models_of`).
//!
//! Pure functions over the canvas show, called every frame by the sidebar
//! and the inspector (and on demand by the palette and the plan's menu),
//! on the window's thread. Each call walks the tab's fixtures once: cheap for a few
//! hundred, with a handful of models.

use crate::fixtures::Profile;
use crate::model::{Kind, Show};
use crate::patch_bridge::{groups_in_tab, kind_label, unique_group_name};

/// What tells two models apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKey {
    /// A real type, by its slot in `Show::real_types`.
    Real(usize),
    /// Fixtures without a readable type, by their saved profile.
    Unpatched(Profile),
}

/// One model of a tab and its fixtures.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// Which model.
    pub key: ModelKey,
    /// Its chip and heading: the model's name, with the mode when the tab
    /// holds it in two modes, the maker when two makers share the name.
    pub label: String,
    /// Maker, model, mode and channel count.
    pub tooltip: String,
    /// Its fixtures, by index into `Show::elements`, in show order.
    pub members: Vec<usize>,
}

/// The model of one canvas fixture.
#[must_use]
pub fn model_key(show: &Show, index: usize) -> Option<ModelKey> {
    let element = show.elements.get(index)?;
    Some(show.real_types.slot(index).map_or(ModelKey::Unpatched(element.profile), ModelKey::Real))
}

/// Every model among the fixtures of `kind`, in the order of their first
/// fixture in the show.
#[must_use]
pub fn models_in(show: &Show, kind: Kind) -> Vec<Model> {
    models_among(show, show.kind_members(kind))
}

/// The models of the fixtures `picked` (the inspector's selection, which
/// may span both fixture tabs), in the order of their first fixture there;
/// each model's members keep that order.
#[must_use]
pub fn models_of(show: &Show, picked: &[usize]) -> Vec<Model> {
    models_among(show, picked.iter().copied())
}

/// The models of `indices`, labelled against each other.
fn models_among(show: &Show, indices: impl Iterator<Item = usize>) -> Vec<Model> {
    let mut models: Vec<Model> = Vec::new();
    for index in indices {
        let Some(key) = model_key(show, index) else { continue };
        match models.iter_mut().find(|m| m.key == key) {
            Some(model) => model.members.push(index),
            None => models.push(Model { key, label: String::new(), tooltip: String::new(), members: vec![index] }),
        }
    }
    let keys: Vec<ModelKey> = models.iter().map(|m| m.key).collect();
    for model in &mut models {
        (model.label, model.tooltip) = describe(show, model.key, &keys);
    }
    models
}

/// A model's label and tooltip, told apart from the `others` of its tab.
fn describe(show: &Show, key: ModelKey, others: &[ModelKey]) -> (String, String) {
    let slot = match key {
        ModelKey::Unpatched(profile) => return (profile.unpatched.to_owned(), format!("Pas dans le patch : profil type {}", profile.label)),
        ModelKey::Real(slot) => slot,
    };
    let Some(real) = show.real_types.get(slot) else { return ("?".to_owned(), String::new()) };
    let (mut two_modes, mut two_makers) = (false, false);
    for other in others.iter().filter_map(|k| if let ModelKey::Real(s) = k && *s != slot { show.real_types.get(*s) } else { None }) {
        if other.model == real.model {
            two_modes |= other.maker == real.maker;
            two_makers |= other.maker != real.maker;
        }
    }
    let name = if two_makers { format!("{} {}", real.maker, real.model) } else { real.model.clone() };
    let label = if two_modes { format!("{name} · {}", real.mode) } else { name };
    (label, real.describe())
}

/// The filter really applied: the one chosen, or « Tout » (`None`) when
/// its model has left the tab (removed from the patch, undone…).
#[must_use]
pub fn active_filter(models: &[Model], chosen: Option<ModelKey>) -> Option<ModelKey> {
    chosen.filter(|key| models.iter().any(|m| m.key == *key))
}

/// What the list shows: each model the filter keeps, with those of its
/// fixtures whose name holds `search` (any case), in show order. Models
/// with none are left out.
#[must_use]
pub fn shown<'a>(show: &Show, models: &'a [Model], filter: Option<ModelKey>, search: &str) -> Vec<(&'a Model, Vec<usize>)> {
    let needle = search.to_lowercase();
    models
        .iter()
        .filter(|m| filter.is_none_or(|key| key == m.key))
        .map(|m| (m, m.members.iter().copied().filter(|i| show.elements.get(*i).is_some_and(|e| e.name.to_lowercase().contains(&needle))).collect::<Vec<_>>()))
        .filter(|(_, members)| !members.is_empty())
        .collect()
}

/// The model of a fixture, with every fixture of its tab that shares it.
#[must_use]
pub fn same_model(show: &Show, index: usize) -> Option<Model> {
    let kind = show.elements.get(index)?.kind;
    models_in(show, kind).into_iter().find(|m| m.members.contains(&index))
}

/// The name of a block made from `picked` in a fixture tab: the model's
/// when they are all one real model (« MAC Aura XB 2 » if that name is
/// taken), otherwise « Lyres N » or « Fixes N », N being the tab's number
/// of groups plus one.
#[must_use]
pub fn new_block_name(show: &Show, kind: Kind, picked: &[usize]) -> String {
    let keys: Vec<Option<ModelKey>> = picked.iter().map(|i| model_key(show, *i)).collect();
    let one_real = match keys.first() {
        Some(Some(key @ ModelKey::Real(_))) if keys.iter().all(|k| *k == Some(*key)) => Some(*key),
        _ => None,
    };
    let model = one_real.and_then(|key| models_in(show, kind).into_iter().find(|m| m.key == key));
    let base = model.map_or_else(|| format!("{} {}", kind_label(kind), groups_in_tab(show, kind).len() + 1), |m| m.label);
    unique_group_name(show, &base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{SPOT, WASH};
    use crate::patch_bridge::{GroupChoice, add};
    use sl_show::fixture_type::{Home, Resolution, mode};
    use sl_show::{Address, Attribute as Real, Command, Fixture, FixtureId, FixtureType, Position, builtin};
    use std::path::Path;

    fn demo() -> Show {
        Show::demo(Path::new("x"), Path::new("x"))
    }

    fn fixture(id: u32, ty: usize, mode: usize) -> Fixture {
        Fixture { id: FixtureId(id), name: format!("Lyre {id}"), fixture_type: ty, mode, address: Some(Address { universe: 1, channel: u16::try_from(id - 100).unwrap() * 20 }), position: Position::default() }
    }

    /// A wash by `maker`, in two modes.
    fn aura(maker: &str) -> FixtureType {
        let pan = || (Real::Pan, Resolution::Coarse, Home::HALF);
        let dimmer = || (Real::Dimmer, Resolution::Coarse, Home::ZERO);
        let extended = mode("Étendu", &[pan(), dimmer(), (Real::Zoom, Resolution::Coarse, Home::HALF)]);
        FixtureType { manufacturer: maker.to_owned(), name: "MAC Aura XB".to_owned(), modes: vec![mode("Standard", &[pan(), dimmer()]), extended], wheels: Vec::new() }
    }

    /// Two Lyre basique (101, 102), then a MAC Aura XB in each mode (103,
    /// 104), all patched in Lyres.
    fn patched() -> (Show, sl_show::Show) {
        let mut show = Show::empty(Path::new("x"));
        let mut patch = sl_show::Show::new();
        patch.apply(Command::AddType(aura("Martin"))).unwrap();
        let aura = patch.patch().types.len() - 1;
        let heads = vec![fixture(101, builtin::MOVING_HEAD, 0), fixture(102, builtin::MOVING_HEAD, 0), fixture(103, aura, 0), fixture(104, aura, 1)];
        add(&mut show, &mut patch, heads, Kind::MovingHead, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        (show, patch)
    }

    #[test]
    fn the_lyres_filter_counts_each_model_and_keeps_the_search() {
        let show = demo();
        let models = models_in(&show, Kind::MovingHead);
        let chips: Vec<(&str, usize)> = models.iter().map(|m| (m.label.as_str(), m.members.len())).collect();
        assert_eq!(chips, vec![("Spot (hors patch)", 8), ("Wash (hors patch)", 6)]);
        let washes = shown(&show, &models, Some(ModelKey::Unpatched(WASH)), "WASH 3");
        assert_eq!(washes.len(), 1);
        assert_eq!(washes[0].1, vec![10], "Wash 3 only: the search still applies");
        // « Tout »: every model, each with its fixtures, in show order.
        let all = shown(&show, &models, None, "");
        assert_eq!(all.iter().map(|(m, members)| (m.key, members.len())).collect::<Vec<_>>(), vec![(ModelKey::Unpatched(SPOT), 8), (ModelKey::Unpatched(WASH), 6)]);
        assert!(shown(&show, &models, None, "zzz").is_empty());
    }

    #[test]
    fn a_model_in_two_modes_has_two_chips_named_by_mode() {
        let (show, _) = patched();
        let labels: Vec<String> = models_in(&show, Kind::MovingHead).into_iter().map(|m| m.label).collect();
        assert_eq!(labels, vec!["Lyre basique", "MAC Aura XB · Standard", "MAC Aura XB · Étendu"]);
        let tooltip = &models_in(&show, Kind::MovingHead)[0].tooltip;
        assert_eq!(tooltip, "Générique · Lyre basique · Standard · 11 canaux");
    }

    #[test]
    fn two_makers_with_one_model_name_are_told_apart() {
        let (mut show, mut patch) = patched();
        patch.apply(Command::AddType(aura("Clone"))).unwrap();
        let clone = patch.patch().types.len() - 1;
        add(&mut show, &mut patch, vec![fixture(105, clone, 0)], Kind::MovingHead, &GroupChoice::Without).unwrap();
        crate::real_types::sync(&mut show, &patch);
        let labels: Vec<String> = models_in(&show, Kind::MovingHead).into_iter().map(|m| m.label).collect();
        assert_eq!(labels[3], "Clone MAC Aura XB");
    }

    #[test]
    fn a_filter_on_a_vanished_model_falls_back_to_all() {
        let (mut show, mut patch) = patched();
        let chosen = model_key(&show, 2);
        assert_eq!(active_filter(&models_in(&show, Kind::MovingHead), chosen), chosen);
        let before = patch.clone();
        patch.apply(Command::RemoveFixture(FixtureId(103))).unwrap();
        crate::real_types::sync(&mut show, &patch);
        assert_eq!(active_filter(&models_in(&show, Kind::MovingHead), chosen), None, "back to « Tout »");
        patch = before;
        crate::real_types::sync(&mut show, &patch);
        assert_eq!(model_key(&show, 2), chosen, "the same model again after the undo");
    }

    #[test]
    fn selecting_by_model_takes_every_fixture_of_the_model() {
        let (show, _) = patched();
        let model = same_model(&show, 1).unwrap();
        assert_eq!((model.label.as_str(), model.members), ("Lyre basique", vec![0, 1]));
    }

    #[test]
    fn a_selection_names_its_models_in_selection_order() {
        let (show, _) = patched();
        let models = models_of(&show, &[2, 0, 1]);
        let chips: Vec<(&str, &[usize])> = models.iter().map(|m| (m.label.as_str(), m.members.as_slice())).collect();
        assert_eq!(chips, [("MAC Aura XB", &[2][..]), ("Lyre basique", &[0, 1][..])], "one Aura mode in this selection: no mode in its name");
    }

    #[test]
    fn a_block_of_one_model_is_named_after_it() {
        let (mut show, _) = patched();
        assert_eq!(new_block_name(&show, Kind::MovingHead, &[0, 1]), "Lyre basique");
        show.groups.push(crate::model::Group { name: "Lyre basique".to_owned(), kind: Some(Kind::MovingHead), members: Vec::new(), locked: false });
        assert_eq!(new_block_name(&show, Kind::MovingHead, &[0, 1]), "Lyre basique 2");
        assert_eq!(new_block_name(&show, Kind::MovingHead, &[0, 2]), "Lyres 2", "two models");
        // The demo: hors patch, two groups of lyres already.
        assert_eq!(new_block_name(&demo(), Kind::MovingHead, &[0, 1]), "Lyres 3");
    }
}
