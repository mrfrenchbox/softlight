//! What each request of the AI does to the show, through the functions
//! the window's own buttons use, so the AI plays by the same rules as a
//! hand: colours, intensities, attributes, looks, movements and palettes
//! go through the Palettes panel's rules (`tiles::changes`, then
//! `tiles::give`: set by hand, over the cues); a surface's media and
//! effects as the inspector sets them (in the live state, not held, so a
//! cue bringing another video still shows: `model/by_hand.rs`); its
//! opacity, blend mode and volume by hand, as the inspector's rows; scenes
//! and cues by `store_scene`, `update_scene`, `new_cue_from_selection`,
//! `launch_scene`, `go` and `toggle_cue`; the big timelines as the
//! command palette (`start_timeline`, `toggle_timeline`, `stop_timeline`);
//! « Enchaînement auto » as the top bar's button. The plan is `plan.rs`'s,
//! this computer and the show's file `computer.rs`'s. Never the patch.
//!
//! Every value is checked before anything changes: a level outside 0..1,
//! a tempo outside 20..300, a name that matches nothing is refused, and
//! the show is left as it was. The blackout can only be put on, the
//! lasers only cut.
//!
//! The kind of a request (`kind`) tells the bridge what to do around it:
//! a setting becomes one step of the undo history; playing is never one
//! (as by hand); undo and redo go to the history itself; what this
//! computer keeps, to the window.
//!
//! Called by `ai_bridge.rs` on the window's thread, under the
//! application's lock.

use sl_mcp::protocol::{EffectChoice, Outcome, Request};

use super::names::{self, fold};
use super::{plan, reading};
use crate::fixtures::Attribute;
use crate::history::{History, Way};
use crate::media::Category;
use crate::model::{Focus, Going, Show, attr_setting};
use crate::state::{EffectSlot, Setting, Value, VideoKey};
use crate::tiles::{self, Action, Family};

/// The lowest and highest tempo, as the top bar allows.
const BPM_RANGE: std::ops::RangeInclusive<f32> = 20.0..=300.0;
/// « Normal » and « Addition », by their place in `state::BLEND_MODES`:
/// the two blend modes softlight draws. The others are listed there for
/// later (« version finale ») and draw as Normal, so the AI is not
/// offered them.
const NORMAL: usize = 0;
const ADDITION: usize = 1;

/// What the bridge does around a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Reads only.
    Read,
    /// Changes what the show keeps: one step of the history.
    Setting,
    /// Plays (a scene, a cue, the master…): never a step, as by hand.
    Playing,
    /// Ctrl+Z or Ctrl+Y.
    History(Way),
    /// A preference of this computer (the tempo's source, the sound) or
    /// the show's file: never a step, carried out by the window
    /// (`computer.rs`).
    Computer,
}

/// The kind of `request`.
#[must_use]
pub const fn kind(request: &Request) -> Kind {
    match request {
        Request::GetShowState
        | Request::ListFixtures
        | Request::ListGroups
        | Request::ListScenes
        | Request::ListCues
        | Request::ListSurfaces
        | Request::ListMedia
        | Request::ListLooks { .. }
        | Request::GetHistory
        | Request::ListTimelines => Kind::Read,
        Request::SetColor { .. }
        | Request::SetIntensity { .. }
        | Request::SetAttribute { .. }
        | Request::PlayLook { .. }
        | Request::StopMovements { .. }
        | Request::ReleaseAll
        | Request::SetSurfaceMedia { .. }
        | Request::SetSurfaceEffects { .. }
        | Request::SetSurfaceOpacity { .. }
        | Request::StoreScene { .. }
        | Request::UpdateScene
        | Request::CreateCue { .. }
        | Request::SetSurfaceBlend { .. }
        | Request::SetSurfaceVolume { .. }
        | Request::MoveSurface { .. }
        | Request::MoveFixture { .. }
        | Request::TurnFixtures { .. } => Kind::Setting,
        Request::LaunchScene { .. }
        | Request::Go
        | Request::ToggleCue { .. }
        | Request::StopAllCues
        | Request::SetMaster { .. }
        | Request::SetTempo { .. }
        | Request::Blackout
        | Request::SetVideo { .. }
        | Request::StartTimeline { .. }
        | Request::PauseTimeline
        | Request::StopTimeline
        | Request::SetAuto { .. }
        | Request::CutLasers => Kind::Playing,
        Request::Undo => Kind::History(Way::Undo),
        Request::Redo => Kind::History(Way::Redo),
        Request::SetTempoSource { .. } | Request::SetVideoSound { .. } | Request::SetSoundVolume { .. } | Request::SaveShow => Kind::Computer,
    }
}

/// Carries out a request that reads, sets or plays (undo and redo are the
/// bridge's: `ai_bridge.rs`; this computer's, the window's:
/// `computer.rs`). `history` is only read.
pub fn carry_out(show: &mut Show, history: &History, request: Request) -> Outcome {
    match answer(show, history, request) {
        Ok(text) => Outcome::Done(text),
        Err(why) => Outcome::Refused(why),
    }
}

fn answer(show: &mut Show, history: &History, request: Request) -> Result<String, String> {
    match request {
        Request::GetShowState => Ok(reading::show_state(show)),
        Request::ListFixtures => Ok(reading::fixtures(show)),
        Request::ListGroups => Ok(reading::groups(show)),
        Request::ListScenes => Ok(reading::scenes(show)),
        Request::ListCues => Ok(reading::cues(show)),
        Request::ListSurfaces => Ok(reading::surfaces(show)),
        Request::ListMedia => Ok(reading::media(show)),
        Request::ListLooks { targets } => Ok(reading::looks(show, &names::fixtures(show, &targets)?.0)),
        Request::GetHistory => Ok(reading::history(history)),
        Request::ListTimelines => Ok(reading::timelines(show)),
        Request::SetColor { targets, color } => set_color(show, &targets, &color),
        Request::SetIntensity { targets, level } => {
            let level = unit(level, "level")?;
            play_action(show, &targets, &Action::Intensity(level), &format!("intensité {:.0} %", level * 100.0))
        }
        Request::SetAttribute { targets, attribute, value } => set_attribute(show, &targets, &attribute, value),
        Request::PlayLook { targets, family, label, row } => play_look(show, &targets, &family, &label, row.as_deref()),
        Request::StopMovements { targets } => {
            let (fixtures, _) = names::fixtures(show, &targets)?;
            let stops = tiles::stop_moves(show, &fixtures);
            if stops.is_empty() {
                return Ok(format!("aucun mouvement à arrêter sur {}", names::said(&targets)));
            }
            tiles::give(show, stops);
            Ok(format!("mouvements arrêtés sur {}", names::said(&targets)))
        }
        Request::ReleaseAll => {
            show.revert_all_fixtures();
            Ok("tout relâché : les projecteurs reviennent à la scène".to_owned())
        }
        Request::SetSurfaceMedia { surface, media } => set_surface_media(show, &surface, media.as_deref()),
        Request::SetSurfaceEffects { surface, effects } => set_surface_effects(show, &surface, &effects),
        Request::SetSurfaceOpacity { surface, level } => {
            let level = unit(level, "level")?;
            let i = surface_index(show, &surface)?;
            show.set_by_hand(Setting::SurfaceOpacity(i), Value::Number(level));
            Ok(format!("opacité {:.0} % sur « {} »", level * 100.0, show.surfaces[i].name))
        }
        Request::StoreScene { name } => store_scene(show, &name),
        Request::UpdateScene => {
            let Some(scene) = show.current_scene.and_then(|i| show.scenes.get(i)).map(|s| s.name.clone()) else {
                return Err("aucune scène en cours : lance-en une, ou enregistre une nouvelle scène. Rien n'a été fait.".to_owned());
            };
            show.update_scene();
            Ok(format!("scène « {scene} » mise à jour avec ce qui joue"))
        }
        Request::CreateCue { name, targets } => create_cue(show, &name, &targets),
        Request::SetSurfaceBlend { surface, mode } => set_surface_blend(show, &surface, &mode),
        Request::SetSurfaceVolume { surface, level } => set_surface_volume(show, &surface, level),
        Request::MoveSurface { surface, x, y } => plan::move_surface(show, &surface, x, y),
        Request::MoveFixture { fixture, x, y } => plan::move_fixture(show, &fixture, x, y),
        Request::TurnFixtures { targets, angle } => plan::turn_fixtures(show, &targets, angle),
        Request::LaunchScene { scene } => {
            let i = names::find(show.scenes.iter().map(|s| s.name.as_str()), &scene, "La scène", "list_scenes")?;
            show.launch_scene(i);
            Ok(format!("scène « {} » lancée (fondu {:.1} s)", show.scenes[i].name, show.scenes[i].fade))
        }
        Request::Go => {
            if show.scenes.is_empty() {
                return Err("aucune scène dans ce show : rien à lancer.".to_owned());
            }
            show.go();
            let name = show.current_scene.and_then(|i| show.scenes.get(i)).map_or("?", |s| s.name.as_str());
            Ok(format!("Go : scène « {name} »"))
        }
        Request::ToggleCue { cue } => {
            let i = names::find(show.cues.iter().map(|c| c.name.as_str()), &cue, "La cue", "list_cues")?;
            show.toggle_cue(i);
            Ok(format!("cue « {} » {}", show.cues[i].name, if show.cue_running(i) { "lancée" } else { "arrêtée" }))
        }
        Request::StopAllCues => {
            let running: Vec<usize> = show.active_cues.iter().map(|(i, _)| *i).collect();
            for i in &running {
                show.toggle_cue(*i);
            }
            Ok(format!("{} cue(s) arrêtée(s)", running.len()))
        }
        Request::SetMaster { level } => {
            show.master = unit(level, "level")?;
            Ok(format!("master à {:.0} %", show.master * 100.0))
        }
        Request::SetTempo { bpm } => {
            if !bpm.is_finite() || !BPM_RANGE.contains(&bpm) {
                return Err(format!("le tempo doit être entre 20 et 300 BPM (reçu {bpm}). Rien n'a été fait."));
            }
            show.set_bpm(bpm);
            Ok(format!("tempo à {bpm:.1} BPM"))
        }
        Request::Blackout => {
            show.blackout = true;
            let lasers = if show.has_laser() { " Les lasers sont coupés aussi : après le noir, seul un humain peut les rallumer." } else { "" };
            Ok(format!("NOIR D'URGENCE déclenché : toute la lumière est coupée. Seul un humain peut le lever.{lasers}"))
        }
        Request::SetVideo { on } => {
            show.video_on = on;
            Ok(if on { "sorties vidéo envoyées sur leurs écrans" } else { "sorties vidéo retirées des écrans" }.to_owned())
        }
        Request::StartTimeline { timeline } => start_timeline(show, &timeline),
        Request::PauseTimeline => pause_timeline(show),
        Request::StopTimeline => Ok(stop_timeline(show)),
        Request::SetAuto { on } => Ok(set_auto(show, on)),
        Request::CutLasers => Ok(cut_lasers(show)),
        Request::Undo | Request::Redo => Err("annuler et refaire passent par l'historique de la fenêtre".to_owned()),
        Request::SetTempoSource { .. } | Request::SetVideoSound { .. } | Request::SetSoundVolume { .. } | Request::SaveShow => Err("ce réglage de l'ordinateur passe par la fenêtre".to_owned()),
    }
}

/// A level checked: 0 to 1, a number.
pub(super) fn unit(value: f32, field: &str) -> Result<f32, String> {
    if value.is_finite() && (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(format!("« {field} » doit être entre 0 et 1 (reçu {value}). Rien n'a été fait."))
    }
}

/// Plays a tile's action on `targets`, as a click on the Palettes panel:
/// each fixture its own way, set by hand. Refused when none can, and for
/// the looks the panel asks about before playing on every fixture
/// (`tiles::needs_confirmation`) when « tous » was named: the AI must name
/// the groups.
fn play_action(show: &mut Show, targets: &[String], action: &Action, what: &str) -> Result<String, String> {
    let (fixtures, every) = names::fixtures(show, targets)?;
    if every && tiles::needs_confirmation(action, true) {
        return Err(format!("« {what} » sur tous les projecteurs demande une confirmation à l'écran : désigne les groupes un par un. Rien n'a été fait."));
    }
    let changes = tiles::changes(show, &fixtures, action, show.tile_choices);
    if changes.is_empty() {
        return Err(format!("aucun de ces projecteurs ({}) ne sait faire « {what} ». Rien n'a été fait.", names::said(targets)));
    }
    let reached = changes.iter().filter_map(|(s, _)| crate::model::fixture_of(*s)).collect::<std::collections::BTreeSet<_>>().len();
    tiles::give(show, changes);
    Ok(format!("{what} sur {} ({reached} projecteur(s))", names::said(targets)))
}

fn set_color(show: &mut Show, targets: &[String], color: &str) -> Result<String, String> {
    let rgb = match color.trim().strip_prefix('#') {
        Some(hex) => parse_hex(hex).ok_or_else(|| format!("couleur « {color} » illisible : écris #RRGGBB (par exemple #FF8000). Rien n'a été fait."))?,
        None => tiles::colors::STANDARD.iter().find(|(name, _)| fold(name) == fold(color)).map(|(_, rgb)| *rgb).ok_or_else(|| {
            let known: Vec<&str> = tiles::colors::STANDARD.iter().map(|(name, _)| *name).collect();
            format!("couleur « {color} » inconnue : écris #RRGGBB, ou l'une de : {}. Rien n'a été fait.", known.join(", "))
        })?,
    };
    let what = format!("couleur {color} (#{:02X}{:02X}{:02X})", rgb[0], rgb[1], rgb[2]);
    play_action(show, targets, &Action::Mix(rgb), &what)
}

fn parse_hex(hex: &str) -> Option<[u8; 3]> {
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// The attribute the AI names: its name in the inspector, or the usual
/// English word.
fn attribute_named(name: &str) -> Option<Attribute> {
    let folded = fold(name).replace(['_', '-'], " ");
    let english = match folded.as_str() {
        "dimmer" | "intensity" | "intensite" => Some(Attribute::Dimmer),
        "strobe" | "shutter" => Some(Attribute::Strobe),
        "pan tilt speed" | "speed" => Some(Attribute::PanTiltSpeed),
        "color wheel" | "colour wheel" => Some(Attribute::ColorWheel),
        "gobo" | "gobo1" => Some(Attribute::Gobo1),
        "gobo rotation" | "gobo1 rotation" => Some(Attribute::Gobo1Rotation),
        "gobo2" => Some(Attribute::Gobo2),
        "prism" => Some(Attribute::Prism),
        "prism rotation" => Some(Attribute::PrismRotation),
        _ => None,
    };
    english.or_else(|| Attribute::ALL.into_iter().find(|a| fold(a.label()) == folded))
}

fn set_attribute(show: &mut Show, targets: &[String], attribute: &str, value: f32) -> Result<String, String> {
    let value = unit(value, "value")?;
    let Some(attribute) = attribute_named(attribute) else {
        let known: Vec<&str> = Attribute::ALL.iter().map(|a| a.label()).collect();
        return Err(format!("attribut « {attribute} » inconnu : l'un de {}. Rien n'a été fait.", known.join(", ")));
    };
    let (fixtures, _) = names::fixtures(show, targets)?;
    let having: Vec<usize> = fixtures.into_iter().filter(|i| show.has_attribute(*i, attribute)).collect();
    if having.is_empty() {
        return Err(format!("aucun de ces projecteurs ({}) n'a « {} ». Rien n'a été fait.", names::said(targets), attribute.label()));
    }
    let changes = having.iter().map(|i| (attr_setting(*i, attribute), Some(Value::Number(value)))).collect();
    tiles::give(show, changes);
    Ok(format!("{} à {:.0} % sur {} ({} projecteur(s))", attribute.label(), value * 100.0, names::said(targets), having.len()))
}

fn play_look(show: &mut Show, targets: &[String], family: &str, label: &str, row: Option<&str>) -> Result<String, String> {
    let Some(family) = Family::ALL.into_iter().find(|f| fold(f.label()) == fold(family) || fold(f.label()).trim_end_matches('s') == fold(family).trim_end_matches('s')) else {
        let known: Vec<&str> = Family::ALL.iter().map(|f| f.label()).collect();
        return Err(format!("famille « {family} » inconnue : l'une de {}. Rien n'a été fait.", known.join(", ")));
    };
    let all = tiles::tiles(show);
    let found: Vec<&tiles::Tile> = all.iter().filter(|t| t.family == family && fold(&t.label) == fold(label) && row.is_none_or(|r| fold(&t.row) == fold(r))).collect();
    let tile = match found.as_slice() {
        [] => return Err(format!("pas de tuile « {label} » dans {} (voir list_looks). Rien n'a été fait.", family.label())),
        [tile] => *tile,
        [first, rest @ ..] if rest.iter().all(|t| t.action == first.action) => *first,
        several => {
            let rows: Vec<&str> = several.iter().map(|t| t.row.as_str()).collect();
            return Err(format!("plusieurs tuiles « {label} » : précise « row » parmi {}. Rien n'a été fait.", rows.join(", ")));
        }
    };
    let action = tile.action.clone();
    let what = format!("{} « {} »", family.label(), tile.label);
    // As the panel: a movement clicked again while it runs stops.
    if matches!(action, Action::Move(_)) {
        let (fixtures, _) = names::fixtures(show, targets)?;
        let changes = tiles::changes(show, &fixtures, &action, show.tile_choices);
        if tiles::is_active(show, &changes) {
            let stops = tiles::stop_moves(show, &fixtures);
            tiles::give(show, stops);
            return Ok(format!("{what} arrêté sur {}", names::said(targets)));
        }
    }
    play_action(show, targets, &action, &what)
}

fn surface_index(show: &Show, surface: &str) -> Result<usize, String> {
    names::find(show.surfaces.iter().map(|s| s.name.as_str()), surface, "La surface", "list_surfaces")
}

/// A surface that plays something: a mask only hides, and the inspector
/// offers it nothing to play.
fn playing_surface(show: &Show, surface: &str) -> Result<usize, String> {
    let i = surface_index(show, surface)?;
    if show.surfaces[i].mask {
        return Err(format!("« {} » est un masque : il cache ce qui est dessous et ne joue rien. Rien n'a été fait.", show.surfaces[i].name));
    }
    Ok(i)
}

/// The blend mode the AI names (`NORMAL`, `ADDITION`).
fn blend_named(mode: &str) -> Result<usize, String> {
    let folded = fold(mode);
    match folded.as_str() {
        "normal" => Ok(NORMAL),
        "addition" | "add" | "additif" => Ok(ADDITION),
        _ if ["produit", "multipl", "ecran", "screen"].iter().any(|later| folded.starts_with(later)) => {
            Err(format!("la fusion « {mode} » n'est pas encore faite dans softlight : Normal ou Addition. Rien n'a été fait."))
        }
        _ => Err(format!("fusion « {mode} » inconnue : Normal ou Addition. Rien n'a été fait.")),
    }
}

fn set_surface_blend(show: &mut Show, surface: &str, mode: &str) -> Result<String, String> {
    let chosen = blend_named(mode)?;
    let i = playing_surface(show, surface)?;
    // As the inspector's « Fusion »: by hand.
    show.set_by_hand(Setting::SurfaceBlend(i), Value::Index(Some(chosen)));
    Ok(format!("fusion {} sur « {} »", crate::state::BLEND_MODES[chosen], show.surfaces[i].name))
}

/// The volume of the video a surface plays, as its « Lecture ici » row
/// (shown only while it plays a video).
fn set_surface_volume(show: &mut Show, surface: &str, level: f32) -> Result<String, String> {
    let level = unit(level, "level")?;
    let i = playing_surface(show, surface)?;
    if show.live.media(Setting::SurfaceMedia(i)).and_then(|m| show.video_file(m)).is_none() {
        return Err(format!("la surface « {} » ne joue pas de vidéo : son volume ne servirait à rien. Rien n'a été fait.", show.surfaces[i].name));
    }
    show.set_by_hand(Setting::SurfaceVideo(i, VideoKey::Volume), Value::Number(level));
    Ok(format!("volume {:.0} % sur « {} » (sous le volume général)", level * 100.0, show.surfaces[i].name))
}

fn set_surface_media(show: &mut Show, surface: &str, media: Option<&str>) -> Result<String, String> {
    let i = surface_index(show, surface)?;
    let chosen = match media {
        None => None,
        Some(media) => {
            let m = names::find(show.library.iter().map(|m| m.name.as_str()), media, "Le média", "list_media")?;
            if show.library[m].category == Category::Effect {
                return Err(format!("« {} » est un effet : pose-le avec set_surface_effects. Rien n'a été fait.", show.library[m].name));
            }
            Some(m)
        }
    };
    // As the inspector's list: in the live state, not held by hand (a cue
    // bringing another media must still show over it).
    show.live.set(Setting::SurfaceMedia(i), Value::Media(chosen));
    let name = chosen.map_or_else(|| "rien".to_owned(), |m| format!("« {} »", show.library[m].name));
    Ok(format!("{name} sur la surface « {} »", show.surfaces[i].name))
}

fn set_surface_effects(show: &mut Show, surface: &str, effects: &[EffectChoice]) -> Result<String, String> {
    let i = surface_index(show, surface)?;
    let mut slots = Vec::with_capacity(effects.len());
    for choice in effects {
        let m = names::find(show.library.iter().map(|m| m.name.as_str()), &choice.effect, "L'effet", "list_media")?;
        if show.library[m].category != Category::Effect {
            return Err(format!("« {} » n'est pas un effet (voir list_media, section Effets). Rien n'a été fait.", show.library[m].name));
        }
        slots.push(EffectSlot { media: m, amount: unit(choice.amount, "amount")? });
    }
    let said: Vec<String> = slots.iter().map(|s| format!("{} {:.0} %", show.library[s.media].name, s.amount * 100.0)).collect();
    // As the inspector: in the live state, not held by hand.
    show.live.set(Setting::SurfaceEffects(i), Value::Effects(slots));
    Ok(format!("effets de « {} » : {}", show.surfaces[i].name, if said.is_empty() { "aucun".to_owned() } else { said.join(", ") }))
}

/// A name the AI gives, checked: not empty.
fn given_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("le nom est vide. Rien n'a été fait.".to_owned());
    }
    Ok(name.to_owned())
}

fn store_scene(show: &mut Show, name: &str) -> Result<String, String> {
    let name = given_name(name)?;
    show.store_scene();
    if let Some(scene) = show.scenes.last_mut() {
        scene.name.clone_from(&name);
    }
    Ok(format!("scène « {name} » enregistrée (n° {}), elle devient la scène en cours", show.scenes.len()))
}

/// A cue from the settings of `targets`, as « Nouvelle cue avec ces
/// réglages » on them; what the window shows (selection, focus, the
/// timeline's clip) is put back as it was.
fn create_cue(show: &mut Show, name: &str, targets: &[String]) -> Result<String, String> {
    let name = given_name(name)?;
    let (fixtures, _) = names::fixtures(show, targets)?;
    let kept = (std::mem::take(&mut show.selection), show.focus, show.clip);
    show.focus = Focus::Fixtures;
    show.selection = fixtures.into_iter().collect();
    show.new_cue_from_selection();
    (show.selection, show.focus, show.clip) = kept;
    let empty = show.cues.last().is_some_and(|c| c.state.iter().next().is_none());
    if empty {
        show.cues.pop();
        return Err(format!("ces projecteurs ({}) n'ont aucun réglage à mettre dans une cue. Rien n'a été fait.", names::said(targets)));
    }
    if let Some(cue) = show.cues.last_mut() {
        cue.name.clone_from(&name);
    }
    Ok(format!("cue « {name} » créée (n° {}) avec les réglages de {}", show.cues.len(), names::said(targets)))
}

// ------------------------------------------------------- big timelines

fn timeline_index(show: &Show, timeline: &str) -> Result<usize, String> {
    names::find(show.timelines.iter().map(|t| t.name.as_str()), timeline, "La grande timeline", "list_timelines")
}

/// The name of the big timeline in place, if one is.
fn in_place(show: &Show) -> Option<(usize, String)> {
    let index = show.running_timeline()?.index;
    Some((index, show.timelines.get(index)?.name.clone()))
}

/// As the palette's « Lancer la timeline »: from its start, in place of
/// the one there.
fn start_timeline(show: &mut Show, timeline: &str) -> Result<String, String> {
    let i = timeline_index(show, timeline)?;
    show.start_timeline(i, 0.0);
    let waits = matches!(show.running_timeline().map(|r| r.going), Some(Going::Waiting { .. }));
    Ok(format!("grande timeline « {} » lancée{}", show.timelines[i].name, if waits { " : elle part au début de la mesure suivante" } else { "" }))
}

/// The transport's play and pause, for the timeline in place only (the
/// AI starts another with `start_timeline`).
fn pause_timeline(show: &mut Show) -> Result<String, String> {
    let Some((index, name)) = in_place(show) else {
        return Err("aucune grande timeline en place : lances-en une avec start_timeline. Rien n'a été fait.".to_owned());
    };
    let ended = show.running_timeline().is_some_and(|r| r.going == Going::Ended);
    show.toggle_timeline(index);
    Ok(match show.running_timeline().map(|r| r.going) {
        Some(Going::Paused) => format!("grande timeline « {name} » en pause"),
        Some(_) if ended => format!("grande timeline « {name} » relancée depuis son début"),
        Some(_) => format!("grande timeline « {name} » relancée là où elle était"),
        None => format!("grande timeline « {name} » retirée : elle attendait encore sa mesure"),
    })
}

fn stop_timeline(show: &mut Show) -> String {
    let Some((_, name)) = in_place(show) else { return "aucune grande timeline en place : rien à retirer".to_owned() };
    show.stop_timeline();
    format!("grande timeline « {name} » retirée : la scène continue")
}

// ------------------------------------------------ auto and the lasers

/// As the top bar's « Auto » button (the AI asked: no question on screen).
fn set_auto(show: &mut Show, on: bool) -> String {
    if show.auto.on == on {
        return format!("l'enchaînement auto était déjà {}", if on { "lancé" } else { "arrêté" });
    }
    show.set_auto(on);
    if !on {
        return "enchaînement auto arrêté : la scène en cours reste".to_owned();
    }
    let waits = if show.running_timeline().is_some() { " Il attend que la grande timeline en place soit retirée." } else { "" };
    format!("enchaînement auto lancé : une nouvelle scène tous les {} temps, dans l'ordre de la liste.{waits}", show.auto.settings.beats)
}

/// The lasers' switch off; nothing here lights it.
fn cut_lasers(show: &mut Show) -> String {
    if !show.has_laser() {
        return "ce show n'a pas de laser : rien à couper".to_owned();
    }
    let was_on = show.laser_on;
    show.cut_lasers();
    if was_on { "lasers coupés. Seul un humain peut les rallumer, depuis l'écran." } else { "les lasers étaient déjà coupés" }.to_owned()
}
