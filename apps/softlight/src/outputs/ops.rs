//! What can be done to a whole output: delete it, duplicate it, change its
//! type, and « Calculer depuis le recouvrement », which gives a projector
//! the soft edges where its zone overlaps another projector's on the plan.
//!
//! Asked from the Sorties list (right-click), the plan (right-click on a
//! frame), the output inspector and the palette (`Action::Output`), on the
//! window's thread; `run` carries them out. Only `Show::focus` names an
//! output by its place, so deleting one renumbers just that.

use egui::{Rect, RichText, Ui};
use egui_phosphor::regular as icon;

use super::{Destination, Output, OutputKind, Side, sent_side};
use crate::model::{Focus, Show};
use crate::theme;

/// How far a copy lands from its original, in metres.
const COPY_SHIFT: f32 = 0.5;
/// A neighbour counts for a side only when the overlap runs along at least
/// this part of that side (a diagonal neighbour in a grid does not).
const MIN_ALONG: f32 = 0.5;

/// Something done to output `usize` (its place in `Show::outputs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputAction {
    /// A copy, shifted a little, in preview.
    Duplicate(usize),
    /// Removed from the show.
    Delete(usize),
    /// Becomes another type.
    SetKind(usize, OutputKind),
    /// Soft edges from the overlap with other projectors on the plan.
    EdgesFromOverlap(usize),
}

/// Why an action cannot be done now, if it cannot: Live mode, or a
/// padlock for a deletion. In French, for the status bar and greyed items.
#[must_use]
pub fn refusal(show: &Show, action: OutputAction) -> Option<&'static str> {
    let index = match action {
        OutputAction::Duplicate(i) | OutputAction::Delete(i) | OutputAction::SetKind(i, _) | OutputAction::EdgesFromOverlap(i) => i,
    };
    let output = show.outputs.get(index)?;
    if !show.layout_editable() {
        return Some("Mode Live : les sorties ne changent pas pendant le show.");
    }
    (matches!(action, OutputAction::Delete(_)) && output.locked).then_some("Sortie verrouillée : retire le cadenas pour la supprimer.")
}

/// Carries out `action`, unless it is refused (then the status bar says
/// why) or names no output.
pub fn run(ctx: &egui::Context, show: &mut Show, action: OutputAction) {
    if let Some(reason) = refusal(show, action) {
        crate::files::notify(ctx, reason, false);
        return;
    }
    match action {
        OutputAction::Duplicate(index) => duplicate(show, index),
        OutputAction::Delete(index) => delete(show, index),
        OutputAction::SetKind(index, kind) => {
            if let Some(output) = show.outputs.get_mut(index) {
                output.set_kind(kind);
                if kind == OutputKind::Laser {
                    crate::laser_media::add_built_ins(&mut show.library);
                }
            }
        }
        OutputAction::EdgesFromOverlap(index) => {
            let text = edges_from_overlap(show, index);
            crate::files::notify(ctx, text, false);
        }
    }
}

/// Removes output `index`; the inspector closes if it showed it.
pub fn delete(show: &mut Show, index: usize) {
    if index >= show.outputs.len() {
        return;
    }
    show.outputs.remove(index);
    show.focus = match show.focus {
        Focus::Output(i) if i == index => Focus::Fixtures,
        Focus::Output(i) if i > index => Focus::Output(i - 1),
        other => other,
    };
}

/// Adds a copy of output `index` at the end of the list, its zone shifted
/// a little, shown only in preview (a screen shows one output), and opens
/// it in the inspector.
pub fn duplicate(show: &mut Show, index: usize) {
    let Some(original) = show.outputs.get(index) else { return };
    let mut copy = original.clone();
    copy.id = super::fresh_id(&show.outputs);
    copy.name = format!("{} (copie)", original.name);
    copy.region = copy.region.translate(egui::Vec2::splat(COPY_SHIFT));
    copy.destination = Destination::Preview;
    copy.awaited_screen = None;
    (copy.ndi, copy.local) = (false, false);
    copy.locked = false;
    // A box is driven by one output.
    if let Some(laser) = &mut copy.laser {
        laser.device = None;
    }
    show.outputs.push(copy);
    show.focus = Focus::Output(show.outputs.len() - 1);
}

/// For each side of `zone` on the plan, the part of the zone another zone
/// covers there: left and right as a part of the width, top and bottom of
/// the height (the widest overlap wins). An overlap counts for a side
/// only when it reaches that side and runs along at least `MIN_ALONG` of
/// it.
#[must_use]
pub fn overlaps(zone: Rect, others: &[Rect]) -> [(Side, f32); 4] {
    let mut found = Side::ALL.map(|side| (side, 0.0_f32));
    for other in others {
        let shared = zone.intersect(*other);
        if !shared.is_positive() || zone.width() <= 0.0 || zone.height() <= 0.0 {
            continue;
        }
        let (across, down) = (shared.width() / zone.width(), shared.height() / zone.height());
        let sides = [
            (Side::Left, shared.left() <= zone.left() && shared.right() < zone.right(), across, down),
            (Side::Right, shared.right() >= zone.right() && shared.left() > zone.left(), across, down),
            (Side::Top, shared.top() <= zone.top() && shared.bottom() < zone.bottom(), down, across),
            (Side::Bottom, shared.bottom() >= zone.bottom() && shared.top() > zone.top(), down, across),
        ];
        for (slot, (side, reaches, part, along)) in found.iter_mut().zip(sides) {
            if reaches && along >= MIN_ALONG {
                *slot = (side, slot.1.max(part));
            }
        }
    }
    found
}

/// Whether an output is a projector that lights the wall in this show: on,
/// and sent to a screen or waiting for its own to be plugged in. One shown
/// in preview only lights nothing: blending with it would leave a dark band.
fn lights_the_wall(output: &Output) -> bool {
    output.kind == OutputKind::Projector && output.enabled && (output.destination != Destination::Preview || output.awaited_screen.is_some())
}

/// Gives projector `index` the soft edges its zone's overlaps with the
/// other projectors ask for (sides without overlap get none), through its
/// turns and mirrors. Projectors switched off or in preview only do not
/// count (`lights_the_wall`). Returns the line for the status bar, which
/// names those left out.
pub fn edges_from_overlap(show: &mut Show, index: usize) -> String {
    let Some(zone) = show.outputs.get(index).map(|o| o.region) else { return String::new() };
    let others = || show.outputs.iter().enumerate().filter(move |(i, o)| *i != index && o.kind == OutputKind::Projector).map(|(_, o)| o);
    let lit: Vec<Rect> = others().filter(|o| lights_the_wall(o)).map(|o| o.region).collect();
    let left_out: Vec<String> = others().filter(|o| !lights_the_wall(o) && o.region.intersect(zone).is_positive()).map(|o| format!("« {} »", o.name)).collect();
    let left_out = if left_out.is_empty() { String::new() } else { format!(" Pas compté (coupé, ou sans écran) : {}.", left_out.join(", ")) };
    let Some(output) = show.outputs.get_mut(index) else { return String::new() };
    let found = overlaps(zone, &lit);
    let s = &mut output.settings;
    let mut parts = Vec::new();
    for side in Side::ALL {
        s.edges.get_mut(side).width = 0.0;
    }
    for (side, part) in found {
        let sent = sent_side(side, s.quarter_turns, s.flip_h, s.flip_v);
        let width = part.min(super::MAX_EDGE);
        s.edges.get_mut(sent).width = width;
        if width > 0.0 {
            parts.push(format!("{} {:.0} %", sent.label().to_lowercase(), width * 100.0));
        }
    }
    if parts.is_empty() {
        format!("« {} » ne recouvre aucun autre vidéoprojecteur en service sur le plan : pas de fondu.{left_out}", output.name)
    } else {
        format!("Fondu de « {} » calculé depuis le recouvrement : {}.{left_out}", output.name, parts.join(", "))
    }
}
/// The actions of the output with the inspector's focus, for the palette.
#[must_use]
pub fn palette_entries(show: &Show) -> Vec<(OutputAction, String)> {
    let Focus::Output(index) = show.focus else { return Vec::new() };
    let Some(output) = show.outputs.get(index) else { return Vec::new() };
    let name = &output.name;
    let mut list = vec![
        (OutputAction::Duplicate(index), format!("Dupliquer la sortie « {name} »")),
        (OutputAction::Delete(index), format!("Supprimer la sortie « {name} »")),
    ];
    for kind in OutputKind::ALL.into_iter().filter(|k| *k != output.kind) {
        list.push((OutputAction::SetKind(index, kind), format!("Changer « {name} » en {}", kind.label())));
    }
    if output.kind == OutputKind::Projector {
        list.push((OutputAction::EdgesFromOverlap(index), format!("Fondu de « {name} » depuis le recouvrement")));
    }
    list
}

/// The menu of output `index` (right-click on its row or its frame on the
/// plan): duplicate, change type, delete. Returns what was chosen.
pub fn output_menu(ui: &mut Ui, index: usize) -> Option<OutputAction> {
    let mut chosen = None;
    if ui.button(format!("{}  Dupliquer", icon::COPY)).clicked() {
        chosen = Some(OutputAction::Duplicate(index));
    }
    ui.menu_button(format!("{}  Changer de type", icon::SWAP), |ui| {
        for kind in OutputKind::ALL {
            if ui.button(format!("{}  {}", kind.icon(), kind.label())).clicked() {
                chosen = Some(OutputAction::SetKind(index, kind));
            }
        }
    });
    if ui.button(RichText::new(format!("{}  Supprimer", icon::TRASH)).color(theme::DANGER)).clicked() {
        chosen = Some(OutputAction::Delete(index));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Vec2};
    use std::path::Path;

    fn show_with(count: usize) -> Show {
        let mut show = Show::empty(Path::new("pas-de-materiaux"));
        for i in 0..count {
            #[allow(clippy::cast_precision_loss)] // a few outputs
            let x = i as f32 * 6.0;
            let mut output = Output::new(&format!("VP {i}"), OutputKind::Projector, Rect::from_min_size(Pos2::new(x, 0.0), Vec2::new(5.0, 3.0)), (1920, 1080));
            output.destination = Destination::Monitor(i);
            show.outputs.push(output);
        }
        show
    }

    #[test]
    fn deleting_an_output_renumbers_the_focus() {
        let mut show = show_with(3);
        show.focus = Focus::Output(2);
        delete(&mut show, 0);
        assert_eq!(show.outputs.len(), 2);
        assert_eq!(show.focus, Focus::Output(1), "still on « VP 2 »");
        assert_eq!(show.outputs[1].name, "VP 2");
        delete(&mut show, 1);
        assert_eq!(show.focus, Focus::Fixtures, "its own inspector closes");
        delete(&mut show, 9);
        assert_eq!(show.outputs.len(), 1);
    }

    #[test]
    fn a_copy_lands_beside_in_preview_and_is_opened() {
        let mut show = show_with(1);
        show.outputs[0].destination = Destination::Monitor(1);
        show.outputs[0].settings.edges.left.width = 0.2;
        show.outputs[0].locked = true;
        duplicate(&mut show, 0);
        let copy = &show.outputs[1];
        assert_eq!(copy.name, "VP 0 (copie)");
        assert_eq!(copy.destination, Destination::Preview, "never two outputs on one screen");
        assert_eq!(copy.settings, show.outputs[0].settings);
        assert!(!copy.locked);
        assert_eq!(copy.region.min, show.outputs[0].region.min + Vec2::splat(COPY_SHIFT));
        assert_eq!(show.focus, Focus::Output(1));
    }

    #[test]
    fn live_mode_and_a_padlock_refuse() {
        let mut show = show_with(1);
        show.outputs[0].locked = true;
        assert!(refusal(&show, OutputAction::Delete(0)).is_some());
        assert_eq!(refusal(&show, OutputAction::Duplicate(0)), None);
        show.mode = crate::model::Mode::Live;
        assert!(refusal(&show, OutputAction::Duplicate(0)).is_some());
        assert!(refusal(&show, OutputAction::SetKind(0, OutputKind::LedScreen)).is_some());
    }

    #[test]
    fn the_overlap_of_two_frames_gives_each_its_soft_edge() {
        let left = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.0, 5.0));
        let right = Rect::from_min_size(Pos2::new(8.0, 0.3), Vec2::new(10.0, 5.0));
        let found = overlaps(left, &[right]);
        assert_eq!(found[1], (Side::Right, 0.2));
        assert_eq!((found[0].1, found[2].1, found[3].1), (0.0, 0.0, 0.0), "slightly lower, but not stacked");
        assert!((overlaps(right, &[left])[0].1 - 0.2).abs() < 1e-5);
    }

    #[test]
    fn a_diagonal_neighbour_gives_no_soft_edge() {
        let a = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.0, 5.0));
        let corner = Rect::from_min_size(Pos2::new(8.0, 4.0), Vec2::new(10.0, 5.0));
        assert!(overlaps(a, &[corner]).iter().all(|(_, part)| *part == 0.0));
    }

    #[test]
    fn edges_from_the_overlap_follow_a_projector_hung_upside_down() {
        let mut show = show_with(2);
        show.outputs[1].region = show.outputs[1].region.translate(Vec2::new(-2.0, 0.0));
        show.outputs[0].settings.quarter_turns = 2;
        show.outputs[0].settings.edges.top.width = 0.3;
        let text = edges_from_overlap(&mut show, 0);
        let edges = show.outputs[0].settings.edges;
        // Its right on the plan is its left as sent.
        assert!((edges.left.width - 0.2).abs() < 1e-5, "{edges:?}");
        assert_eq!((edges.right.width, edges.top.width), (0.0, 0.0));
        assert!(text.contains("gauche 20 %"), "{text}");
        edges_from_overlap(&mut show, 1);
        assert!((show.outputs[1].settings.edges.left.width - 0.2).abs() < 1e-5);
    }

    #[test]
    fn an_led_wall_is_not_blended_with() {
        let mut show = show_with(2);
        show.outputs[1].region = show.outputs[1].region.translate(Vec2::new(-2.0, 0.0));
        show.outputs[1].set_kind(OutputKind::LedScreen);
        edges_from_overlap(&mut show, 0);
        assert!(!show.outputs[0].settings.edges.any());
    }

    #[test]
    fn a_projector_switched_off_or_in_preview_only_is_not_blended_with() {
        let overlapping = || {
            let mut show = show_with(2);
            show.outputs[1].region = show.outputs[1].region.translate(Vec2::new(-2.0, 0.0));
            show
        };
        let mut show = overlapping();
        show.outputs[1].enabled = false;
        let text = edges_from_overlap(&mut show, 0);
        assert!(!show.outputs[0].settings.edges.any());
        assert!(text.contains("« VP 1 »") && text.contains("coupé"), "it says who was left out: {text}");
        let mut show = overlapping();
        show.outputs[1].destination = Destination::Preview;
        edges_from_overlap(&mut show, 0);
        assert!(!show.outputs[0].settings.edges.any());
        // Its screen is only unplugged: it is a projector of this show.
        show.outputs[1].awaited_screen = Some(crate::output_window::ScreenId { name: "EPSON".to_owned(), width: 1920, height: 1080, rank: 0 });
        edges_from_overlap(&mut show, 0);
        assert!((show.outputs[0].settings.edges.right.width - 0.2).abs() < 1e-5);
        // Far away, it is not worth a word.
        let mut show = show_with(2);
        show.outputs[1].enabled = false;
        assert!(!edges_from_overlap(&mut show, 0).contains("VP 1"));
    }

    #[test]
    fn the_palette_offers_the_focused_output_s_actions() {
        let mut show = show_with(2);
        assert!(palette_entries(&show).is_empty());
        show.focus = Focus::Output(1);
        let entries = palette_entries(&show);
        assert!(entries.iter().any(|(a, _)| *a == OutputAction::Delete(1)));
        assert!(entries.iter().any(|(a, label)| *a == OutputAction::SetKind(1, OutputKind::LedScreen) && label.contains("Écran LED")));
        assert!(entries.iter().any(|(a, _)| *a == OutputAction::EdgesFromOverlap(1)));
    }
}
