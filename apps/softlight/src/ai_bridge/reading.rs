//! What the AI reads of the show, as plain French text: the state at a
//! glance, and the lists it names things from (numbered from 1, as
//! `names.rs` reads them back), with the places on the plan the plan's
//! tools take (`plan.rs`: metres, two decimals). Nothing here changes the
//! show. What this computer keeps is added by the window (`computer.rs`).
//!
//! Called by `orders.rs` on the window's thread, under the application's
//! lock; each list is a few microseconds on a large show.

use std::fmt::Write as _;

use crate::edit_rules::PlanItem;
use crate::fixtures::Attribute;
use crate::history::History;
use crate::model::{Cell, Going, Kind, Member, Mode, Show};
use crate::show_timeline::{AtEnd, Clock, Unit};
use crate::state::{BLEND_MODES, Setting, VideoKey};
use crate::tiles::{self, Family};

/// The show at a glance.
#[must_use]
pub fn show_state(show: &Show) -> String {
    let mode = match show.mode {
        Mode::Edit => "Édition",
        Mode::Live => "Live (plan et patch verrouillés)",
    };
    let scene = show.current_scene.and_then(|i| show.scenes.get(i)).map_or_else(|| "aucune".to_owned(), |s| format!("« {} »", s.name));
    let cues: Vec<String> = show.active_cues.iter().filter_map(|(i, _)| show.cues.get(*i)).map(|c| format!("« {} »", c.name)).collect();
    let mut text = String::new();
    let _ = writeln!(text, "Mode : {mode}");
    let _ = writeln!(text, "Noir d'urgence : {}", if show.blackout { "ACTIF (seul un humain peut le lever)" } else { "non" });
    let _ = writeln!(text, "Master : {:.0} %", show.master * 100.0);
    let _ = writeln!(text, "Tempo : {:.1} BPM", show.bpm);
    let auto = if show.auto.on { format!("lancé, une scène tous les {} temps", show.auto.settings.beats) } else { "arrêté".to_owned() };
    let _ = writeln!(text, "Enchaînement auto : {auto}");
    let _ = writeln!(text, "Grande timeline en place : {}", timeline_in_place(show).unwrap_or_else(|| "aucune".to_owned()));
    let _ = writeln!(text, "Vidéo envoyée aux écrans : {}", if show.video_on { "oui" } else { "non" });
    if show.has_laser() {
        let _ = writeln!(text, "Lasers : {}", if show.laser_on { "allumés (bouton « Laser » de la barre du haut)" } else { "coupés (seul un humain peut les allumer, depuis l'écran)" });
    }
    let _ = writeln!(
        text,
        "Plateau : {:.2} × {:.2} m (les places du plan sont en mètres depuis son coin en haut à gauche, lointain jardin ; le public est en bas)",
        show.stage.width(),
        show.stage.depth()
    );
    let _ = writeln!(text, "Scène en cours : {scene}");
    let _ = writeln!(text, "Cues qui jouent : {}", if cues.is_empty() { "aucune".to_owned() } else { cues.join(", ") });
    let _ = writeln!(
        text,
        "{} projecteur(s), {} groupe(s), {} surface(s), {} scène(s), {} cue(s), {} média(s), {} palette(s)",
        show.elements.len(),
        show.groups.len(),
        show.surfaces.len(),
        show.scenes.len(),
        show.cues.len(),
        show.library.len(),
        show.palettes.len()
    );
    text
}

/// The fixtures: number, name, groups, patched or not, what they can do.
#[must_use]
pub fn fixtures(show: &Show) -> String {
    if show.elements.is_empty() {
        return "Aucun projecteur dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, element) in show.elements.iter().enumerate() {
        let groups: Vec<&str> = show.groups.iter().filter(|g| g.members.contains(&Member::Fixture(i))).map(|g| g.name.as_str()).collect();
        let patched = element.fixture.map_or_else(|| "hors patch".to_owned(), |n| format!("patché n° {n} ({})", element.address));
        let mut can: Vec<&str> = Vec::new();
        if tiles::colors::takes_color(show, i) {
            can.push("couleur");
        }
        can.extend(Attribute::ALL.iter().filter(|a| !is_spare(**a) && show.has_attribute(i, **a)).map(|a| a.label()));
        let laser = if show.is_laser(i) { " — LASER" } else { "" };
        let angle = if element.kind == Kind::LedBar { format!(", angle {:.0}°", element.bar.angle) } else { String::new() };
        let locked = if show.is_locked(PlanItem::Fixture(i)) { ", verrouillé" } else { "" };
        let _ = writeln!(
            text,
            "{}. {} — groupe(s) : {} — {patched}{laser} — sait : {} — plan ({:.2} ; {:.2}) m{angle}{locked}",
            i + 1,
            element.name,
            if groups.is_empty() { "aucun".to_owned() } else { groups.join(", ") },
            can.join(", "),
            element.pos.x,
            element.pos.y
        );
    }
    text
}

/// The free channels, never offered by name.
const fn is_spare(attribute: Attribute) -> bool {
    matches!(attribute, Attribute::Extra1 | Attribute::Extra2 | Attribute::Extra3 | Attribute::Extra4 | Attribute::Extra5 | Attribute::Extra6 | Attribute::Extra7 | Attribute::Extra8)
}

/// The groups and their members.
#[must_use]
pub fn groups(show: &Show) -> String {
    if show.groups.is_empty() {
        return "Aucun groupe dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, group) in show.groups.iter().enumerate() {
        let members: Vec<&str> = group
            .members
            .iter()
            .filter_map(|m| match m {
                Member::Fixture(f) => show.elements.get(*f).map(|e| e.name.as_str()),
                Member::Surface(s) => show.surfaces.get(*s).map(|s| s.name.as_str()),
            })
            .collect();
        let _ = writeln!(text, "{}. {} : {}", i + 1, group.name, if members.is_empty() { "vide".to_owned() } else { members.join(", ") });
    }
    text
}

/// The scenes, the current one marked.
#[must_use]
pub fn scenes(show: &Show) -> String {
    if show.scenes.is_empty() {
        return "Aucune scène dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, scene) in show.scenes.iter().enumerate() {
        let current = if show.current_scene == Some(i) { " [en cours]" } else { "" };
        let _ = writeln!(text, "{}. {} — fondu {:.1} s{}{current}", i + 1, scene.name, scene.fade, bank_of(show, scene.cell));
    }
    text
}

/// « , banque « … » », when the show has several.
fn bank_of(show: &Show, cell: Option<Cell>) -> String {
    let name = cell.filter(|_| show.banks.len() > 1).and_then(|c| show.banks.get(c.bank));
    name.map_or_else(String::new, |name| format!(", banque « {name} »"))
}

/// The bank and the column of a cue: in one column, one cue plays.
fn cell_of(show: &Show, cell: Option<Cell>) -> String {
    cell.map_or_else(String::new, |c| format!("{}, colonne {}", bank_of(show, cell), c.column + 1))
}

/// The cues, the running ones marked.
#[must_use]
pub fn cues(show: &Show) -> String {
    if show.cues.is_empty() {
        return "Aucune cue dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, cue) in show.cues.iter().enumerate() {
        let running = if show.cue_running(i) { " [joue]" } else { "" };
        let _ = writeln!(text, "{}. {}{}{running}", i + 1, cue.name, cell_of(show, cue.cell));
    }
    text
}

/// The surfaces, with what each is set to play.
#[must_use]
pub fn surfaces(show: &Show) -> String {
    if show.surfaces.is_empty() {
        return "Aucune surface dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, surface) in show.surfaces.iter().enumerate() {
        let bounds = surface.shape.bounds();
        let locked = if show.is_locked(PlanItem::Surface(i)) { ", verrouillée" } else { "" };
        let turned = if surface.turn == 0.0 { String::new() } else { format!(", tournée de {:.0}°", surface.turn) };
        let place = format!("milieu ({:.2} ; {:.2}) m, {:.2} × {:.2} m{turned}{locked}", bounds.center().x, bounds.center().y, bounds.width(), bounds.height());
        let plays = if surface.mask { "masque : cache ce qui est dessous, ne joue rien".to_owned() } else { surface_plays(show, i) };
        let _ = writeln!(text, "{}. {} — {plays} — {place}", i + 1, surface.name);
    }
    text
}

/// What surface `i` is set to play, and how.
fn surface_plays(show: &Show, i: usize) -> String {
    let name = |m: usize| show.library.get(m).map_or("?", |m| m.name.as_str());
    let media = show.live.media(Setting::SurfaceMedia(i));
    let shown = media.map_or_else(|| "rien".to_owned(), |m| format!("« {} »", name(m)));
    let effects: Vec<String> = show.live.effects(Setting::SurfaceEffects(i)).iter().map(|e| format!("{} ({:.0} %)", name(e.media), e.amount * 100.0)).collect();
    let opacity = show.live.number(Setting::SurfaceOpacity(i), 1.0);
    let blend = show.live.index(Setting::SurfaceBlend(i)).and_then(|b| BLEND_MODES.get(b)).copied().unwrap_or(BLEND_MODES[0]);
    let volume = media.filter(|m| show.video_file(*m).is_some()).map_or_else(String::new, |m| {
        let level = show.live.number(Setting::SurfaceVideo(i, VideoKey::Volume), show.media_video(m, VideoKey::Volume));
        format!(" — volume {:.0} %", level * 100.0)
    });
    format!("média : {shown} — effets : {} — opacité {:.0} % — fusion {blend}{volume}", if effects.is_empty() { "aucun".to_owned() } else { effects.join(", ") }, opacity * 100.0)
}

/// The big timeline in place and how it goes, if one is.
fn timeline_in_place(show: &Show) -> Option<String> {
    let running = show.running_timeline()?;
    let timeline = show.timelines.get(running.index)?;
    Some(format!("« {} » ({})", timeline.name, going(timeline.clock.unit(), running.going, running.at)))
}

/// How a timeline in place goes, and where its playhead is.
fn going(unit: Unit, going: Going, at: f64) -> String {
    let at = match unit {
        Unit::Beats => format!("{at:.1} temps"),
        Unit::Seconds => format!("{at:.1} s"),
    };
    match going {
        Going::Waiting { .. } => format!("attend sa mesure, à {at}"),
        Going::Playing => format!("joue, à {at}"),
        Going::Paused => format!("en pause, à {at}"),
        Going::Ended => format!("finie, à {at}"),
    }
}

/// The big timelines: their clock, length and end, the one in place marked.
#[must_use]
pub fn timelines(show: &Show) -> String {
    if show.timelines.is_empty() {
        return "Aucune grande timeline dans ce show.".to_owned();
    }
    let mut text = String::new();
    for (i, timeline) in show.timelines.iter().enumerate() {
        let clock = match &timeline.clock {
            Clock::Tempo => "au tempo",
            Clock::Seconds { song: Some(_), .. } => "en secondes, avec un morceau",
            Clock::Seconds { song: None, .. } => "en secondes",
            Clock::Timecode { .. } => "sur un timecode",
        };
        let length = match timeline.clock.unit() {
            Unit::Beats => format!("{:.0} temps", timeline.length),
            Unit::Seconds => format!("{:.1} s", timeline.length),
        };
        let end = match timeline.at_end {
            AtEnd::Stop => "reste sur sa fin",
            AtEnd::Next => "lance la suivante",
            AtEnd::Loop => "reprend au début",
            AtEnd::Go => "fait Go",
        };
        let place = show.running_at(i).map_or_else(String::new, |r| format!(" [en place : {}]", going(timeline.clock.unit(), r.going, r.at)));
        let _ = writeln!(text, "{}. {} — {clock}, {length} — à la fin : {end}{place}", i + 1, timeline.name);
    }
    text
}

/// The media library, with each entry's section.
#[must_use]
pub fn media(show: &Show) -> String {
    if show.library.is_empty() {
        return "La bibliothèque est vide.".to_owned();
    }
    let mut text = String::new();
    for (i, media) in show.library.iter().enumerate() {
        let _ = writeln!(text, "{}. {} ({})", i + 1, media.name, media.category.label());
    }
    text
}

/// The tiles of the Palettes panel `targets` can take, family by family
/// and line by line; those already in place marked.
#[must_use]
pub fn looks(show: &Show, targets: &[usize]) -> String {
    let all = tiles::tiles(show);
    let mut text = String::new();
    for family in Family::ALL {
        let mut rows: Vec<(String, Vec<String>)> = Vec::new();
        for tile in all.iter().filter(|t| t.family == family) {
            let changes = tiles::changes(show, targets, &tile.action, show.tile_choices);
            if changes.is_empty() {
                continue;
            }
            let label = if tiles::is_active(show, &changes) { format!("{} (en place)", tile.label) } else { tile.label.clone() };
            match rows.iter_mut().find(|(row, _)| *row == tile.row) {
                Some((_, labels)) => labels.push(label),
                None => rows.push((tile.row.clone(), vec![label])),
            }
        }
        for (row, labels) in rows {
            let _ = writeln!(text, "{} — {row} : {}", family.label(), labels.join(", "));
        }
    }
    if text.is_empty() {
        return "Ces projecteurs ne savent rien prendre dans le panneau Palettes.".to_owned();
    }
    text
}

/// What Ctrl+Z and Ctrl+Y would do.
#[must_use]
pub fn history(history: &History) -> String {
    format!("Ctrl+Z annulerait : {}\nCtrl+Y referait : {}", history.next_undo().unwrap_or("rien"), history.next_redo().unwrap_or("rien"))
}
