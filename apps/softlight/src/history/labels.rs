//! A step's name, in French, for the ☰ menu (« Annuler : Déplacer la
//! surface ») and the status bar: told from what it changed, the most
//! telling part first (a deleted layer also changes every scene: it is
//! « Supprimer la surface »). `None` of the parts says more: « Modifier
//! le show ».
//!
//! Called once per step, when it is made (`step::diff`), on the window's
//! thread.

use sl_show::Fixture;

use super::edit::{ClipEdit, ListEdit, Pair};
use super::step::Step;
use crate::model::{Element, Group};
use crate::outputs::Output;
use crate::state::Setting;
use crate::show_timeline::ShowTimeline;
use crate::surfaces::Surface;

/// The name when nothing better is known.
pub const GENERIC: &str = "Modifier le show";
/// Two steps the same, in metres: every point was moved as much.
const SAME_STEP: f32 = 1e-4;
/// A drag turns a surface a little at each frame: at its end, each point is
/// where one turn would put it but for this part of the surface's size.
const DRIFT: f32 = 1e-4;

/// The step's name.
#[must_use]
pub fn label(step: &Step) -> String {
    // Fixtures deleted also leave the patch: the deletion says more.
    let deleted = step.elements.as_ref().filter(|e| e.grew() == Some(false)).map(|e| if e.count() == 1 { "Supprimer le projecteur" } else { "Supprimer les projecteurs" });
    let named = [
        deleted,
        step.stage.as_ref().map(|_| "Taille du plateau"),
        step.patch.as_ref().map(|p| patch(&p.before, &p.after)),
        step.elements.as_ref().map(elements),
        surfaces(step),
        step.outputs.as_ref().map(outputs),
        (!step.screens.is_empty()).then_some("Écran de la sortie"),
        // A bank deleted also renumbers the cells of the next ones.
        step.banks.as_ref().map(|b| banks(&b.before, &b.after)),
        step.scenes.as_ref().map(|e| clips(e, &SCENE)),
        step.cues.as_ref().map(|e| clips(e, &CUE)),
        step.timelines.as_ref().map(timelines),
        step.groups.as_ref().map(groups),
        step.library.as_ref().map(|l| if l.added.len() > 1 { "Ajouter des médias" } else { "Ajouter un média" }),
        (!step.media.is_empty()).then_some("Réglages du média"),
        step.midi.as_ref().map(|m| if m.assignments.is_empty() { "Contrôleurs MIDI" } else { "Assignation MIDI" }),
        step.notes.as_ref().map(|_| "Notes"),
        step.palettes.as_ref().map(|_| "Palettes"),
        step.motion.as_ref().map(|_| "Vitesse des moteurs"),
    ];
    named.into_iter().flatten().next().map_or_else(|| live(step), str::to_owned)
}

/// A change of the patch, by what it did.
fn patch(before: &sl_show::Show, after: &sl_show::Show) -> &'static str {
    let (b, a) = (before.patch(), after.patch());
    if a.fixtures.len() > b.fixtures.len() {
        "Ajouter des projecteurs"
    } else if a.fixtures.len() < b.fixtures.len() {
        "Retirer du patch"
    } else if a.types.len() != b.types.len() {
        "Importer un type de projecteur"
    } else if a.fixtures != b.fixtures {
        fixtures(&b.fixtures, &a.fixtures)
    } else if before.outputs() != after.outputs() {
        "Destinations DMX"
    } else {
        "Patch"
    }
}

/// What changed of the patch's fixtures, the same ones before and after:
/// a mode that does not fit where the fixture is moves it too.
fn fixtures(before: &[Fixture], after: &[Fixture]) -> &'static str {
    let count = |differs: fn(&Fixture, &Fixture) -> bool| before.iter().zip(after).filter(|(b, a)| differs(b, a)).count();
    let kinds = [
        (count(|b, a| b.mode != a.mode), "Mode du projecteur", "Mode des projecteurs"),
        (count(|b, a| b.address != a.address), "Adresse DMX", "Adresses DMX"),
        (count(|b, a| b.name != a.name), "Nom du projecteur", "Noms des projecteurs"),
    ];
    kinds.into_iter().find(|(n, ..)| *n > 0).map_or("Patch", |(n, one, several)| if n == 1 { one } else { several })
}

/// A part of an item, by its name, and whether it differs in two of them.
type Part<T> = (&'static str, fn(&T, &T) -> bool);

/// What changed of one item: the first of `parts` that differs.
fn first_of<T>(pair: &Pair<T>, parts: &[Part<T>]) -> Option<&'static str> {
    parts.iter().find(|(_, differs)| differs(&pair.before, &pair.after)).map(|(name, _)| *name)
}

fn elements(edit: &ListEdit<Element>) -> &'static str {
    match edit {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => "Ajouter des projecteurs",
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => "Projecteurs",
        ListEdit::InPlace(changes) => {
            // A bar turned, stretched by a corner (its centre moves too) or
            // its pixels reversed: one bar at a time (`canvas/bar_handles.rs`).
            let reshaped = changes.first().and_then(|(_, p)| {
                first_of(p, &[("Tourner le projecteur", |a, b| a.bar.angle != b.bar.angle), ("Étirer le projecteur", |a, b| a.bar.size() != b.bar.size()), ("Inverser le sens des pixels", |a, b| a.bar.reversed != b.bar.reversed), ("Hauteur et accroche", |a, b| a.mount != b.mount)])
            });
            if let Some(label) = reshaped {
                return label;
            }
            let moved = changes.iter().filter(|(_, p)| p.before.pos != p.after.pos).count();
            match moved {
                0 => changes
                    .first()
                    .and_then(|(_, p)| first_of(p, &[("Cadenas du projecteur", |a, b| a.locked != b.locked), ("Groupe du projecteur", |a, b| a.group != b.group), ("Nom du projecteur", |a, b| a.name != b.name)]))
                    .unwrap_or("Projecteurs"),
                1 => "Déplacer le projecteur",
                _ => "Déplacer les projecteurs",
            }
        }
    }
}

fn surfaces(step: &Step) -> Option<&'static str> {
    if !step.moved.is_empty() {
        return Some("Ordre des calques");
    }
    Some(match step.surfaces.as_ref()? {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() + 1 => "Ajouter des surfaces",
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => "Ajouter une surface",
        ListEdit::Scattered { removed: false, .. } => "Ajouter des surfaces",
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => "Supprimer la surface",
        ListEdit::InPlace(changes) => changes.first().and_then(|(_, p)| surface(p)).unwrap_or("Surface"),
    })
}

fn surface(pair: &Pair<Surface>) -> Option<&'static str> {
    if pair.before.shape != pair.after.shape {
        return Some(if turned_whole(&pair.before, &pair.after) {
            "Tourner la surface"
        } else if moved_whole(&pair.before, &pair.after, SAME_STEP) {
            "Déplacer la surface"
        } else {
            "Déformer la surface"
        });
    }
    first_of(
        pair,
        &[
            ("Nom de la surface", |a, b| a.name != b.name),
            ("Cadenas de la surface", |a, b| a.locked != b.locked),
            ("Masque", |a, b| a.mask != b.mask),
            ("Découpes", |a, b| a.cutouts != b.cutouts),
            ("Grille fine", |a, b| a.warp != b.warp),
            ("Bords adoucis", |a, b| a.feather != b.feather),
            ("Cadrage de l'image", |a, b| a.frame != b.frame),
        ],
    )
}

/// Whether the shape was turned by hand and not reshaped as well (as
/// « Remettre droite » does): turned as much, it was already this one.
fn turned_whole(before: &Surface, after: &Surface) -> bool {
    let drift = SAME_STEP.max(DRIFT * after.around().size().max_elem());
    before.turn != after.turn && moved_whole(&before.turned_to(after.turn), after, drift)
}

/// Whether every handle moved by the same step, within `tolerance` metres:
/// the shape was moved, not reshaped.
fn moved_whole(before: &Surface, after: &Surface, tolerance: f32) -> bool {
    let (b, a) = (before.shape.handles(), after.shape.handles());
    let Some(delta) = b.first().zip(a.first()).map(|(b, a)| *a - *b) else { return false };
    b.len() == a.len() && b.iter().zip(&a).all(|(b, a)| ((*a - *b) - delta).length() < tolerance)
}

fn outputs(edit: &ListEdit<Output>) -> &'static str {
    match edit {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => "Ajouter une sortie",
        ListEdit::Scattered { removed: false, .. } => "Ajouter une sortie",
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => "Supprimer la sortie",
        ListEdit::InPlace(changes) => changes
            .first()
            .and_then(|(_, p)| {
                first_of(
                    p,
                    &[
                        ("Type de la sortie", |a, b| a.kind != b.kind),
                        ("Cadre de la sortie", |a, b| a.region != b.region),
                        ("Calage de la sortie", |a, b| a.settings != b.settings),
                        ("Taille de la sortie", |a, b| a.resolution != b.resolution || a.led != b.led),
                        ("Nom de la sortie", |a, b| a.name != b.name),
                        ("Cadenas de la sortie", |a, b| a.locked != b.locked),
                        ("Sortie active", |a, b| a.enabled != b.enabled),
                    ],
                )
            })
            .unwrap_or("Sortie"),
    }
}

/// The names of a scene's or a cue's changes.
struct ClipWords {
    added: &'static str,
    removed: &'static str,
    state: &'static str,
    timeline: &'static str,
    name: &'static str,
    fade: &'static str,
    cell: &'static str,
}

const SCENE: ClipWords = ClipWords { added: "Enregistrer la scène", removed: "Supprimer la scène", state: "Mettre à jour la scène", timeline: "Timeline de la scène", name: "Nom de la scène", fade: "Fondu de la scène", cell: "Case de la scène" };
const CUE: ClipWords = ClipWords { added: "Nouvelle cue", removed: "Supprimer la cue", state: "Réglages de la cue", timeline: "Animation de la cue", name: "Nom de la cue", fade: "Cue", cell: "Case de la cue" };

fn clips<T: super::edit::Item<Edit = ClipEdit>>(edit: &ListEdit<T>, words: &ClipWords) -> &'static str {
    match edit {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => words.added,
        ListEdit::Scattered { removed: false, .. } => words.added,
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => words.removed,
        ListEdit::InPlace(changes) => match changes.first().map(|(_, e)| e) {
            Some(e) if !e.state.is_empty() => words.state,
            Some(e) if e.timeline.is_some() => words.timeline,
            Some(e) if e.name.is_some() => words.name,
            Some(e) if e.fade.is_none() && e.cell.is_some() => words.cell,
            _ => words.fade,
        },
    }
}

fn timelines(edit: &ListEdit<ShowTimeline>) -> &'static str {
    match edit {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => "Nouvelle grande timeline",
        ListEdit::Scattered { removed: false, .. } => "Nouvelle grande timeline",
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => "Supprimer la grande timeline",
        ListEdit::InPlace(changes) => changes
            .first()
            .and_then(|(_, p)| {
                first_of(
                    p,
                    &[
                        ("Horloge de la grande timeline", |a, b| a.clock != b.clock),
                        ("Blocs de la grande timeline", |a, b| a.blocks != b.blocks),
                        ("Courbes de la grande timeline", |a, b| a.lanes != b.lanes),
                        ("Marqueurs de la grande timeline", |a, b| a.markers != b.markers),
                        ("Scène qui lance la grande timeline", |a, b| a.launched_by != b.launched_by),
                    ],
                )
            })
            .unwrap_or("Grande timeline"),
    }
}

fn banks(before: &[String], after: &[String]) -> &'static str {
    match after.len().cmp(&before.len()) {
        std::cmp::Ordering::Greater => "Nouvelle banque",
        std::cmp::Ordering::Less => "Supprimer la banque",
        std::cmp::Ordering::Equal => "Nom de la banque",
    }
}

fn groups(edit: &ListEdit<Group>) -> &'static str {
    match edit {
        ListEdit::Splice { before, after, .. } if after.len() > before.len() => "Nouveau groupe",
        ListEdit::Scattered { removed: false, .. } => "Nouveau groupe",
        ListEdit::Splice { .. } | ListEdit::Scattered { .. } => "Supprimer le groupe",
        ListEdit::InPlace(changes) => changes
            .first()
            .and_then(|(_, p)| first_of(p, &[("Membres du groupe", |a, b| a.members != b.members), ("Nom du groupe", |a, b| a.name != b.name), ("Cadenas du groupe", |a, b| a.locked != b.locked)]))
            .unwrap_or("Groupe"),
    }
}

/// A change of live settings: their kind when they are all of one kind
/// (« Intensité », « Opacité »…), « Réglages » otherwise.
fn live(step: &Step) -> String {
    let mut kinds = step.live.iter().map(|c| kind(c.change.setting)).chain(step.gone.iter().map(|k| kind(k.setting)));
    let Some(first) = kinds.next() else { return GENERIC.to_owned() };
    if kinds.all(|k| k == first) { first.to_owned() } else { "Réglages".to_owned() }
}

/// What kind of setting it is, as the inspector names it.
fn kind(setting: Setting) -> &'static str {
    match setting {
        Setting::FixtureIntensity(_) => "Intensité",
        Setting::FixtureColor(_) => "Couleur",
        Setting::FixturePixelMap(_) => "Pixel mapping",
        Setting::Attr(_, attribute) => attribute.label(),
        Setting::AttrFx(..) | Setting::SurfaceParamFx(..) | Setting::SurfaceOpacityFx(_) | Setting::SurfaceAdjustFx(..) | Setting::MediaParamFx(..) | Setting::MediaVideoFx(..) | Setting::SurfaceVideoFx(..) => "Effet au tempo",
        Setting::MediaVideo(_, key) | Setting::SurfaceVideo(_, key) => key.label(),
        Setting::SurfaceMedia(_) => "Média de la surface",
        Setting::SurfaceEffects(_) => "Effets de la surface",
        Setting::SurfaceOpacity(_) => "Opacité",
        Setting::SurfaceVisible(_) => "Visible",
        Setting::SurfaceParam(..) | Setting::MediaParam(..) => "Réglage du média",
        Setting::SurfaceSpan(_) => "Image étalée",
        Setting::SurfaceAdjust(_, adjust) => adjust.label(),
        Setting::SurfaceBlend(_) => "Fusion",
        Setting::SurfacePlace(_, place) | Setting::FixturePlace(_, place) => place.label(),
    }
}
