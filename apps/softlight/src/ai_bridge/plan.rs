//! What the AI changes on the plan, as a hand does there or in the
//! inspector: a surface moved whole (`Shape::translate`, as the plan's drag
//! and the arrow keys: its holes, warp and picture framing are its own and
//! follow), a fixture moved (`Element::pos`), fixed fixtures turned
//! (`Bar::turned_to`, as the inspector's « Angle »). By the same rules as
//! a hand (`edit_rules.rs`): only in Edit mode, never what is locked, alone
//! or by its group. The open tab does not matter: the AI names what it
//! moves, as the inspector's fields do.
//!
//! A place is in metres from the stage's top left corner, the audience at
//! the bottom (`model/stage.rs`). Every value is checked before anything
//! moves. Each change is one step of the history (`ai_bridge.rs`,
//! `carry_out_noted`), which Live refuses to undo, as any plan step.
//!
//! Called by `orders.rs` on the window's thread, under the application's
//! lock.

use egui::Pos2;

use super::names;
use crate::edit_rules::PlanItem;
use crate::model::{Kind, Show, Stage};

/// The furthest from the stage's corner a place may be, in metres: twice
/// the largest stage, far beyond any room.
const REACH: f32 = 2.0 * Stage::MAX_SIDE;
/// The widest angle a fixed fixture takes, either way, in degrees.
const HALF_TURN: f32 = 180.0;

/// What every plan tool answers in Live.
const LIVE: &str = "mode Live : le plan est verrouillé pendant le show (repasser en Édition, touche E, se fait à l'écran). Rien n'a été fait.";

fn editable(show: &Show) -> Result<(), String> {
    if show.layout_editable() { Ok(()) } else { Err(LIVE.to_owned()) }
}

/// A place checked: two numbers within reach.
fn place(x: f32, y: f32) -> Result<Pos2, String> {
    let within = |v: f32| v.is_finite() && v.abs() <= REACH;
    if within(x) && within(y) {
        Ok(Pos2::new(x, y))
    } else {
        Err(format!("la place ({x} ; {y}) est hors de portée : des mètres entre -{REACH:.0} et {REACH:.0}. Rien n'a été fait."))
    }
}

fn unlocked(show: &Show, item: PlanItem, name: &str) -> Result<(), String> {
    if show.is_locked(item) {
        Err(format!("« {name} » est verrouillé (lui ou son groupe) : il se déverrouille à l'écran. Rien n'a été fait."))
    } else {
        Ok(())
    }
}

/// A place as the AI reads it back.
fn said(at: Pos2) -> String {
    format!("({:.2} ; {:.2}) m", at.x, at.y)
}

/// The middle of the rectangle around surface `surface` goes to `x`, `y`.
pub fn move_surface(show: &mut Show, surface: &str, x: f32, y: f32) -> Result<String, String> {
    let to = place(x, y)?;
    editable(show)?;
    let i = names::find(show.surfaces.iter().map(|s| s.name.as_str()), surface, "La surface", "list_surfaces")?;
    unlocked(show, PlanItem::Surface(i), &show.surfaces[i].name)?;
    let shape = &mut show.surfaces[i].shape;
    let delta = to - shape.bounds().center();
    shape.translate(delta);
    Ok(format!("surface « {} » déplacée : son milieu en {}", show.surfaces[i].name, said(to)))
}

/// Fixture `fixture`'s middle goes to `x`, `y`.
pub fn move_fixture(show: &mut Show, fixture: &str, x: f32, y: f32) -> Result<String, String> {
    let to = place(x, y)?;
    editable(show)?;
    let i = names::find(show.elements.iter().map(|e| e.name.as_str()), fixture, "Le projecteur", "list_fixtures")?;
    unlocked(show, PlanItem::Fixture(i), &show.elements[i].name)?;
    show.elements[i].pos = to;
    Ok(format!("projecteur « {} » déplacé en {}", show.elements[i].name, said(to)))
}

/// The fixed fixtures among `targets` turned to `angle` degrees; the
/// moving heads are left as they are. All of them or none: one locked
/// refuses the whole order, and is named.
pub fn turn_fixtures(show: &mut Show, targets: &[String], angle: f32) -> Result<String, String> {
    if !angle.is_finite() || angle.abs() > HALF_TURN {
        return Err(format!("l'angle doit être entre -180 et 180 degrés (reçu {angle}). Rien n'a été fait."));
    }
    editable(show)?;
    let (fixtures, _) = names::fixtures(show, targets)?;
    let fixed: Vec<usize> = fixtures.into_iter().filter(|i| show.elements[*i].kind == Kind::LedBar).collect();
    if fixed.is_empty() {
        return Err(format!("aucun projecteur fixe (barre LED, tube) parmi {} : les lyres ne se tournent pas sur le plan. Rien n'a été fait.", names::said(targets)));
    }
    let locked: Vec<&str> = fixed.iter().filter(|i| show.is_locked(PlanItem::Fixture(**i))).map(|i| show.elements[*i].name.as_str()).collect();
    if !locked.is_empty() {
        return Err(format!("verrouillés (eux ou leur groupe) : {}. Rien n'a été fait.", locked.join(", ")));
    }
    for i in &fixed {
        let element = &mut show.elements[*i];
        element.bar = element.bar.turned_to(angle);
    }
    Ok(format!("{} projecteur(s) fixe(s) tourné(s) à {angle:.1}° ({})", fixed.len(), names::said(targets)))
}
