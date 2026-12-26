//! The plan's hover tip: what the thing under the pointer is (a fixture's
//! name, group, address and level; what a drag does to a handle, a
//! surface or an output's frame). Only painted, never a widget: it takes
//! no click, no right-click and no hover from the plan (egui's
//! `show_tooltip_ui` made an area that could catch the pointer, and a
//! fixture under its own tip could no longer be selected nor right-clicked).
//! It also keeps out of the way: shown only once the pointer has rested
//! `REST_SECONDS`, beside the pointer and never under it, hidden while a
//! button is down, a drag is going on or a menu is open (`shown`, `place`).
//!
//! `draw` is called by `canvas::canvas` every frame, on the window's
//! thread; a few text layouts while a tip shows.

use egui::{Color32, FontId, LayerId, Order, Pos2, Rect, Vec2};

use super::Hit;
use crate::model::Show;
use crate::theme;

/// How long the pointer must rest before the tip shows, in seconds.
pub const REST_SECONDS: f32 = 0.5;
/// Where the tip goes from the pointer: below and to the right, clear of
/// the cursor's arrow.
const OFFSET: Vec2 = Vec2::new(16.0, 20.0);
/// Space inside the tip's frame, in points.
const PADDING: f32 = 6.0;
/// Space between two lines, in points.
const LINE_GAP: f32 = 2.0;

/// Whether the tip shows: the pointer rested long enough, no button is
/// down (a click, a drag, a right press about to open a menu) and no menu
/// or popup is open.
#[must_use]
pub fn shown(rested: f32, button_down: bool, menu_open: bool) -> bool {
    rested >= REST_SECONDS && !button_down && !menu_open
}

/// Where a tip of `size` goes for `pointer` on `screen`: below and right
/// of the pointer, flipped to the other side of it near the screen's
/// right or bottom edge, so it never covers the pointer.
#[must_use]
pub fn place(pointer: Pos2, size: Vec2, screen: Rect) -> Rect {
    let mut at = pointer + OFFSET;
    if at.x + size.x > screen.right() {
        at.x = pointer.x - OFFSET.x - size.x;
    }
    if at.y + size.y > screen.bottom() {
        at.y = pointer.y - OFFSET.y - size.y;
    }
    Rect::from_min_size(at.max(screen.min), size)
}

/// One line of the tip: its text, size and colour.
type Line = (String, FontId, Color32);

/// What the tip says about `hit`; nothing for empty space.
fn lines(show: &Show, hit: Hit) -> Vec<Line> {
    let plain = |text: String| vec![(text, theme::body_font(), theme::TEXT)];
    match hit {
        Hit::Fixture(index) => {
            let Some(e) = show.elements.get(index) else { return Vec::new() };
            let group = crate::fixture_menu::group_of(show, index).and_then(|g| show.groups.get(g)).map_or("sans groupe", |g| g.name.as_str());
            vec![
                (e.name.clone(), theme::body_font(), theme::TEXT),
                (format!("{group} · {}", e.address), theme::small_font(), theme::TEXT_MUTED),
                (format!("Sortie {:.0} % · clic droit : actions", show.fixture_level(index) * 100.0), theme::small_font(), theme::TEXT_MUTED),
            ]
        }
        Hit::BarHandle(_, super::BarHandle::Corner(_)) => plain("Glisser pour étirer (le coin opposé reste en place)".to_owned()),
        Hit::BarHandle(_, super::BarHandle::Turn) | Hit::TurnHandle(_) => plain("Glisser pour tourner, par pas de 15° · Alt : librement".to_owned()),
        Hit::Handle(..) => plain("Glisser pour déformer la surface".to_owned()),
        Hit::WarpHandle(..) => plain("Glisser pour courber la surface à cet endroit".to_owned()),
        Hit::CutoutHandle(..) => plain("Glisser pour ajuster la découpe (elle suit la surface)".to_owned()),
        Hit::OutputCorner(..) => plain("Glisser pour agrandir ou réduire la zone diffusée".to_owned()),
        Hit::Output(index) => show.outputs.get(index).map_or_else(Vec::new, |o| plain(format!("Sortie « {} » · glisser le cadre pour déplacer la zone diffusée", o.name))),
        Hit::Surface(index) => show.surfaces.get(index).map_or_else(Vec::new, |s| plain(format!("{} · {}\nGlisser : déplacer · Clic : régler · Déposer un média ici", s.name, s.shape.kind_label()))),
        Hit::Nothing => Vec::new(),
    }
}

/// Paints the tip for `hit` at the pointer, when `shown` says so.
pub fn draw(ctx: &egui::Context, show: &Show, hit: Hit, pointer: Option<Pos2>) {
    let Some(pointer) = pointer else { return };
    let lines = lines(show, hit);
    if lines.is_empty() {
        return;
    }
    let (rested, down) = ctx.input(|i| (i.pointer.time_since_last_movement(), i.pointer.any_down()));
    if !shown(rested, down, egui::Popup::is_any_open(ctx)) {
        if rested < REST_SECONDS {
            ctx.request_repaint_after_secs(REST_SECONDS - rested);
        }
        return;
    }
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, egui::Id::new("softlight-plan-tip")));
    let galleys: Vec<_> = lines.into_iter().map(|(text, font, color)| painter.layout_no_wrap(text, font, color)).collect();
    let width = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
    let height = galleys.iter().map(|g| g.size().y + LINE_GAP).sum::<f32>() - LINE_GAP;
    let frame = place(pointer, Vec2::new(width, height) + Vec2::splat(PADDING * 2.0), ctx.content_rect());
    painter.rect(frame, theme::RADIUS, theme::BG_PANEL, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
    let mut at = frame.min + Vec2::splat(PADDING);
    for galley in galleys {
        let step = galley.size().y + LINE_GAP;
        painter.galley(at, galley, theme::TEXT);
        at.y += step;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_waits_for_the_pointer_to_rest_and_hides_while_a_button_or_a_menu_is_used() {
        assert!(!shown(0.1, false, false), "the pointer just came: not yet");
        assert!(shown(REST_SECONDS, false, false));
        assert!(!shown(2.0, true, false), "a button is down: a click, a drag or a right press");
        assert!(!shown(2.0, false, true), "a menu is open");
    }

    #[test]
    fn the_tip_never_covers_the_pointer_even_near_the_edges() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0));
        let size = Vec2::new(220.0, 60.0);
        for pointer in [Pos2::new(10.0, 10.0), Pos2::new(1275.0, 10.0), Pos2::new(10.0, 795.0), Pos2::new(1275.0, 795.0), Pos2::new(640.0, 400.0)] {
            let tip = place(pointer, size, screen);
            assert!(!tip.expand(4.0).contains(pointer), "{pointer:?} under {tip:?}");
            assert!(screen.contains_rect(tip), "{tip:?} stays on screen");
        }
    }
}
