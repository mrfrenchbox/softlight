//! Ready positions for a group of moving heads (the Palettes panel's
//! Position tiles), as pure geometry tested without a window: each head
//! is aimed from where it stands on the plan, with its own travel in
//! degrees, so « Centre scène » really crosses the beams at the middle of
//! the stage and a fan opens along the group's order.
//!
//! The decided model (`docs/softlight.md` says it in plain words):
//! - the plan's metres are the world's: x from jardin to cour, y from the
//!   lointain to the nez de scène (the audience is beyond, at y > depth);
//!   heads hang at `RIG_HEIGHT` (« en hauteur ») or stand at
//!   `FLOOR_HEIGHT` (« au sol »);
//! - the middle of each axis' course is the reference: pan in the middle
//!   faces the audience, tilt in the middle points the beam straight down
//!   (hung) or straight up (standing); a positive tilt leans the beam
//!   towards where pan points; « pan inversé » mirrors pan for fixtures
//!   whose pan turns the other way;
//! - of the two ways to reach a direction (pan, tilt) and (pan + 180°,
//!   −tilt), the one within the travel and nearest the middle of pan wins;
//!   beyond the travel, the nearest reachable values.
//!
//! Called by `tiles/apply.rs` when a Position tile is clicked or its
//! badge is drawn, on the window's thread.

use egui::Pos2;

/// Height of a hung head, in metres.
pub const RIG_HEIGHT: f32 = 6.0;
/// Height of a head standing on the floor, in metres.
pub const FLOOR_HEIGHT: f32 = 0.4;
/// How far beyond the nez de scène the audience's eyes are, in metres.
const AUDIENCE_DISTANCE: f32 = 6.0;
/// Height of the audience's eyes, in metres.
const EYE_HEIGHT: f32 = 1.7;
/// Where on the stage's depth crossed beams meet the floor (0 lointain,
/// 1 nez de scène).
const CROSS_DEPTH: f32 = 0.75;
/// How much a degree of tilt counts against a degree of pan when choosing
/// the shortest way to a position (tilt moves less far).
const TILT_WEIGHT: f32 = 0.5;
/// Angle a wide fan opens, from its first beam to its last, in degrees.
const FAN_WIDE: f32 = 100.0;
/// Angle a narrow fan opens, in degrees.
const FAN_NARROW: f32 = 40.0;
/// How far a fan's beams lean from the vertical, towards the audience.
const FAN_TILT: f32 = 60.0;
/// How far parallel beams lean from the vertical, towards the audience.
const PARALLEL_TILT: f32 = 30.0;

/// A ready position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    /// Each beam straight at the audience in front of it, at eye level.
    Audience,
    /// Every beam on the middle of the stage's floor.
    Center,
    /// As high as the head turns, leaning away from the audience.
    Ceiling,
    /// The floor at the nez de scène, in front of each head.
    FloorFront,
    /// Mirrored halves: each head on the floor in front of its mirror in
    /// the group's order, beams crossing.
    Cross,
    /// A fan opening along the group's order, wide.
    FanWide,
    /// The same, narrow.
    FanNarrow,
    /// Every beam the same way, towards the audience.
    Parallel,
}

impl Look {
    /// Every ready position, in the panel's order.
    pub const ALL: [Self; 8] = [Self::Audience, Self::Center, Self::Ceiling, Self::FloorFront, Self::Cross, Self::FanWide, Self::FanNarrow, Self::Parallel];

    /// Its name on its tile.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Audience => "Public",
            Self::Center => "Centre scène",
            Self::Ceiling => "Plafond",
            Self::FloorFront => "Sol devant",
            Self::Cross => "Croisé",
            Self::FanWide => "Éventail large",
            Self::FanNarrow => "Éventail serré",
            Self::Parallel => "Parallèle",
        }
    }
}

/// Where the heads are and how they hang.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rig {
    /// The stage's width (jardin to cour), in metres.
    pub width: f32,
    /// The stage's depth (lointain to nez de scène), in metres.
    pub depth: f32,
    /// The heads stand on the floor (else they hang).
    pub floor: bool,
    /// Pan turns the other way.
    pub pan_reversed: bool,
    /// Tilt turns the other way.
    pub tilt_reversed: bool,
}

/// One head of the group: where it is on the plan, and its travel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Head {
    /// Its place on the plan, in metres.
    pub at: Pos2,
    /// Its pan travel from end to end, in degrees.
    pub pan_degrees: f32,
    /// Its tilt travel, in degrees.
    pub tilt_degrees: f32,
    /// Its pan and tilt now (0..1 of each course): a new position is
    /// reached by the shortest way from there.
    pub now: (f32, f32),
}

/// A direction in the world: x towards cour, y towards the audience, z up.
type Direction = [f32; 3];

/// The pan and tilt values (0..1 of each course) that aim each head of
/// one group (in its order) at `look`.
#[must_use]
pub fn aim(look: Look, rig: Rig, heads: &[Head]) -> Vec<(f32, f32)> {
    aim_each(rig, heads, |k| direction(look, rig, heads, k))
}

/// The pan and tilt values that bring every beam to `point` of the floor
/// (metres on the plan), wherever each head is.
#[must_use]
pub fn aim_at(point: Pos2, rig: Rig, heads: &[Head]) -> Vec<(f32, f32)> {
    aim_each(rig, heads, |k| heads.get(k).map_or([0.0, 0.0, -1.0], |head| [point.x - head.at.x, point.y - head.at.y, -height(rig)]))
}

/// How high the heads are, in metres.
const fn height(rig: Rig) -> f32 {
    if rig.floor { FLOOR_HEIGHT } else { RIG_HEIGHT }
}

/// Each head turned the way `direction` gives for it, by its number.
fn aim_each(rig: Rig, heads: &[Head], direction: impl Fn(usize) -> Direction) -> Vec<(f32, f32)> {
    (0..heads.len())
        .filter_map(|k| {
            let head = heads.get(k)?;
            let (pan, tilt) = angles(direction(k), rig.floor);
            let (pan_sign, tilt_sign) = (if rig.pan_reversed { -1.0 } else { 1.0 }, if rig.tilt_reversed { -1.0 } else { 1.0 });
            let now = (degrees_of(head.now.0, head.pan_degrees) * pan_sign, degrees_of(head.now.1, head.tilt_degrees) * tilt_sign);
            let (pan, tilt) = reachable((pan, tilt), head, now);
            let (pan, tilt) = (pan * pan_sign, tilt * tilt_sign);
            Some((unit_of(pan, head.pan_degrees), unit_of(tilt, head.tilt_degrees)))
        })
        .collect()
}

/// Where head `k` of `heads` must point for `look`.
fn direction(look: Look, rig: Rig, heads: &[Head], k: usize) -> Direction {
    let Some(head) = heads.get(k) else { return [0.0, 0.0, -1.0] };
    let from = [head.at.x, head.at.y, height(rig)];
    let toward = |to: Direction| [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    match look {
        Look::Audience => toward([head.at.x, rig.depth + AUDIENCE_DISTANCE, EYE_HEIGHT]),
        Look::Center => toward([rig.width * 0.5, rig.depth * 0.5, 0.0]),
        // Straight up, a hair towards the lointain: a head that cannot
        // reach the vertical leans away from the audience.
        Look::Ceiling => [0.0, -0.01, 1.0],
        Look::FloorFront => toward([head.at.x, rig.depth.max(head.at.y + 1.0), 0.0]),
        Look::Cross => {
            let mirror = heads.get(heads.len() - 1 - k).map_or(head.at, |m| m.at);
            toward([mirror.x, (rig.depth * CROSS_DEPTH).max(head.at.y + 1.0), 0.0])
        }
        Look::FanWide | Look::FanNarrow => {
            let opening = if look == Look::FanWide { FAN_WIDE } else { FAN_NARROW };
            leaning(spread_angle(k, heads.len(), opening), FAN_TILT, rig.floor)
        }
        Look::Parallel => leaning(0.0, PARALLEL_TILT, rig.floor),
    }
}

/// Head `k`'s angle in a fan of `count` heads opening `opening` degrees,
/// from its first to its last.
fn spread_angle(k: usize, count: usize, opening: f32) -> f32 {
    if count < 2 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)] // a few heads
    let fraction = k as f32 / (count - 1) as f32;
    (fraction - 0.5) * opening
}

/// The direction leaning `tilt` degrees from the vertical (down when hung,
/// up when standing) towards `pan` degrees (0: the audience, positive:
/// cour).
fn leaning(pan: f32, tilt: f32, floor: bool) -> Direction {
    let (pan, tilt) = (pan.to_radians(), tilt.to_radians());
    let vertical = if floor { tilt.cos() } else { -tilt.cos() };
    [tilt.sin() * pan.sin(), tilt.sin() * pan.cos(), vertical]
}

/// Pan (from the audience, positive towards cour) and tilt (from the
/// vertical the head rests along), in degrees, of a direction.
fn angles(direction: Direction, floor: bool) -> (f32, f32) {
    let [x, y, z] = direction;
    let length = (x * x + y * y + z * z).sqrt();
    if !(length.is_finite() && length > f32::EPSILON) {
        return (0.0, 0.0);
    }
    let along = if floor { z / length } else { -z / length };
    let tilt = along.clamp(-1.0, 1.0).acos().to_degrees();
    let pan = if x.abs() < f32::EPSILON && y.abs() < f32::EPSILON { 0.0 } else { x.atan2(y).to_degrees() };
    (pan, tilt)
}

/// Of the ways to reach (pan, tilt) — the same, pan a turn further, or pan
/// half a turn further with tilt the other way — the one within the
/// head's travel nearest to where the head is `now` (the shortest way);
/// else the nearest reachable.
fn reachable((pan, tilt): (f32, f32), head: &Head, now: (f32, f32)) -> (f32, f32) {
    let (half_pan, half_tilt) = (head.pan_degrees.max(0.0) * 0.5, head.tilt_degrees.max(0.0) * 0.5);
    let mut best: Option<(f32, (f32, f32))> = None;
    for (p, t) in [(pan, tilt), (pan + 180.0, -tilt)] {
        for turns in -3_i8..=3 {
            let p = p + f32::from(turns) * 360.0;
            let beyond = (p.abs() - half_pan).max(0.0) + (t.abs() - half_tilt).max(0.0);
            // Being within the travel counts first, then the way from where
            // the head is; between equals, tilt forward.
            let backward = if t < 0.0 { 0.01 } else { 0.0 };
            let cost = beyond * 1000.0 + (p - now.0).abs() + (t - now.1).abs() * TILT_WEIGHT + backward;
            if best.is_none_or(|(c, _)| cost < c) {
                best = Some((cost, (p, t)));
            }
        }
    }
    let (p, t) = best.map_or((0.0, 0.0), |(_, angles)| angles);
    (p.clamp(-half_pan, half_pan), t.clamp(-half_tilt, half_tilt))
}

/// A value of a channel (0..1) as an angle from the middle of a course of
/// `travel` degrees; 0 for nonsense.
fn degrees_of(value: f32, travel: f32) -> f32 {
    let degrees = (value - 0.5) * travel;
    if degrees.is_finite() { degrees } else { 0.0 }
}

/// An angle from the middle of a course of `travel` degrees, as a value of
/// the channel (0..1).
fn unit_of(degrees: f32, travel: f32) -> f32 {
    if !(travel.is_finite() && travel > 0.0) {
        return 0.5;
    }
    (0.5 + degrees / travel).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Hero Spot 90's travel: pan 540°, tilt 270°.
    fn hero(x: f32, y: f32) -> Head {
        Head { at: Pos2::new(x, y), pan_degrees: 540.0, tilt_degrees: 270.0, now: (0.5, 0.5) }
    }

    const RIG: Rig = Rig { width: 10.0, depth: 6.0, floor: false, pan_reversed: false, tilt_reversed: false };

    /// Pan and tilt in degrees back from the values.
    fn degrees((pan, tilt): (f32, f32)) -> (f32, f32) {
        ((pan - 0.5) * 540.0, (tilt - 0.5) * 270.0)
    }

    #[test]
    fn a_hung_head_points_down_at_the_middle_of_its_courses() {
        // A head straight above the middle of the stage, aimed at it.
        let aimed = aim(Look::Center, RIG, &[hero(5.0, 3.0)]);
        let (pan, tilt) = degrees(aimed[0]);
        assert!(pan.abs() < 0.1 && tilt.abs() < 0.1, "{pan} {tilt}");
    }

    #[test]
    fn centre_scene_turns_each_head_towards_the_middle() {
        let aimed: Vec<(f32, f32)> = aim(Look::Center, RIG, &[hero(1.0, 3.0), hero(9.0, 3.0)]).into_iter().map(degrees).collect();
        // Towards cour (+x) for the head at jardin, the other way for the other.
        let (left, right) = (aimed[0], aimed[1]);
        assert!((left.0 + right.0).abs() < 0.1 && (left.1 - right.1).abs() < 0.1, "mirrored: {aimed:?}");
        assert!(left.0 > 0.0 && left.1 > 0.0, "towards cour, tilt forward: {left:?}");
        let expected = (4.0_f32 / 6.0).atan().to_degrees();
        assert!((left.1.abs() - expected).abs() < 0.2, "{left:?}: tilt {expected}°");
        assert!((left.0.abs() - 90.0).abs() < 0.2, "pan a quarter turn: {left:?}");
    }

    #[test]
    fn public_leans_each_beam_towards_the_audience() {
        let (pan, tilt) = degrees(aim(Look::Audience, RIG, &[hero(5.0, 1.0)])[0]);
        assert!(pan.abs() < 0.1, "facing the audience: {pan}");
        // 11 m ahead, 4.3 m lower: about 69° from straight down.
        let expected = 11.0_f32.atan2(6.0 - 1.7).to_degrees();
        assert!((tilt - expected).abs() < 0.2, "{tilt} vs {expected}");
    }

    #[test]
    fn a_fan_opens_along_the_groups_order_and_narrow_is_narrower() {
        let heads: Vec<Head> = (0..4_u8).map(|i| hero(3.0 + f32::from(i), 2.0)).collect();
        let wide: Vec<f32> = aim(Look::FanWide, RIG, &heads).into_iter().map(|a| degrees(a).0).collect();
        let narrow: Vec<f32> = aim(Look::FanNarrow, RIG, &heads).into_iter().map(|a| degrees(a).0).collect();
        assert!(wide.windows(2).all(|w| w[0] < w[1]), "in order: {wide:?}");
        assert!((wide[3] - wide[0] - FAN_WIDE).abs() < 0.2, "{wide:?}");
        assert!((narrow[3] - narrow[0] - FAN_NARROW).abs() < 0.2, "{narrow:?}");
    }

    #[test]
    fn crossed_heads_aim_at_their_mirror() {
        let heads = [hero(2.0, 2.0), hero(4.0, 2.0), hero(6.0, 2.0), hero(8.0, 2.0)];
        let pans: Vec<f32> = aim(Look::Cross, RIG, &heads).into_iter().map(|a| degrees(a).0).collect();
        assert!(pans[0] > 0.0 && pans[1] > 0.0, "the jardin half towards cour: {pans:?}");
        assert!(pans[2] < 0.0 && pans[3] < 0.0, "the cour half towards jardin: {pans:?}");
        assert!((pans[0] + pans[3]).abs() < 0.1, "mirrored");
    }

    #[test]
    fn a_point_of_the_floor_is_reached_by_every_beam() {
        let heads = [hero(2.0, 1.0), hero(9.0, 1.0), hero(5.0, 7.0)];
        let point = Pos2::new(6.0, 4.0);
        let rig = Rig { width: 10.0, depth: 8.0, floor: false, pan_reversed: false, tilt_reversed: false };
        for (head, unit) in heads.iter().zip(aim_at(point, rig, &heads)) {
            // From the head, down along the beam to the floor.
            let (pan, tilt) = degrees(unit);
            let reach = RIG_HEIGHT * tilt.to_radians().tan();
            let lands = head.at + reach * egui::Vec2::new(pan.to_radians().sin(), pan.to_radians().cos());
            assert!((lands - point).length() < 0.01, "{lands:?}");
        }
    }

    #[test]
    fn parallel_beams_all_go_the_same_way() {
        let heads = [hero(1.0, 1.0), hero(5.0, 4.0), hero(9.0, 2.0)];
        let aimed = aim(Look::Parallel, RIG, &heads);
        assert!(aimed.windows(2).all(|w| w[0] == w[1]), "{aimed:?}");
        assert!((degrees(aimed[0]).1 - PARALLEL_TILT).abs() < 0.1);
    }

    #[test]
    fn the_ceiling_stops_at_the_end_of_the_tilt_leaning_away_from_the_audience() {
        let (pan, tilt) = degrees(aim(Look::Ceiling, RIG, &[hero(5.0, 3.0)])[0]);
        assert!((tilt.abs() - 135.0).abs() < 0.1, "as far as it turns: {tilt}");
        // Pan in the middle with tilt negative, or pan half a turn away:
        // either way the beam leans towards the lointain.
        let towards_audience = tilt.to_radians().sin() * pan.to_radians().cos();
        assert!(towards_audience < 0.0, "pan {pan}, tilt {tilt}");
        let standing = Rig { floor: true, ..RIG };
        let (_, tilt) = degrees(aim(Look::Ceiling, standing, &[hero(5.0, 3.0)])[0]);
        assert!(tilt.abs() < 1.0, "standing heads point straight up: {tilt}");
    }

    #[test]
    fn a_head_with_a_short_travel_takes_the_other_way_round() {
        // Pan only 180°: a beam towards the lointain is reached with tilt
        // the other way, not by turning pan half a turn.
        let short = Head { at: Pos2::new(5.0, 3.0), pan_degrees: 180.0, tilt_degrees: 270.0, now: (0.5, 0.5) };
        let (pan, tilt) = aim(Look::Ceiling, RIG, &[short])[0];
        assert!((pan - 0.5).abs() < 0.01, "pan in the middle: {pan}");
        assert!(tilt < 0.5, "tilt the other way: {tilt}");
    }

    #[test]
    fn pan_reversed_mirrors_pan_only() {
        let heads = [hero(1.0, 3.0)];
        let normal = aim(Look::Center, RIG, &heads)[0];
        let reversed = aim(Look::Center, Rig { pan_reversed: true, ..RIG }, &heads)[0];
        assert!((normal.0 + reversed.0 - 1.0).abs() < 1e-4 && (normal.1 - reversed.1).abs() < 1e-6);
    }

    #[test]
    fn tilt_reversed_mirrors_tilt_only() {
        let heads = [hero(1.0, 3.0)];
        let normal = aim(Look::Center, RIG, &heads)[0];
        let reversed = aim(Look::Center, Rig { tilt_reversed: true, ..RIG }, &heads)[0];
        assert!((normal.1 + reversed.1 - 1.0).abs() < 1e-4, "{normal:?} {reversed:?}");
    }

    #[test]
    fn a_head_takes_the_shortest_way_from_where_it_is() {
        // At the middle, « Centre scène » from jardin turns pan a quarter
        // turn towards cour.
        let (pan, _) = degrees(aim(Look::Center, RIG, &[hero(1.0, 3.0)])[0]);
        assert!((pan - 90.0).abs() < 0.2, "{pan}");
        // Already turned 200°: three quarters of a turn, tilt the other
        // way, is closer than going back 110°.
        let turned = Head { now: (0.5 + 200.0 / 540.0, 0.5), ..hero(1.0, 3.0) };
        let (pan, tilt) = degrees(aim(Look::Center, RIG, &[turned])[0]);
        assert!((pan - 270.0).abs() < 0.2 && tilt < 0.0, "{pan} {tilt}");
    }

    #[test]
    fn nonsense_never_leaves_the_course() {
        let odd = Head { at: Pos2::new(f32::NAN, 1.0), pan_degrees: 0.0, tilt_degrees: f32::INFINITY, now: (f32::NAN, 2.0) };
        for look in Look::ALL {
            for (pan, tilt) in aim(look, RIG, &[odd, hero(1.0, 1.0)]) {
                assert!((0.0..=1.0).contains(&pan) && (0.0..=1.0).contains(&tilt), "{look:?}");
            }
        }
    }
}
