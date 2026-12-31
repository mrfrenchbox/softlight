//! softlight's laser engine. A laser shows no picture: two small mirrors
//! move one beam along lines, tens of thousands of points a second. This
//! crate turns lines into those points and hands them to a laser box. It
//! knows nothing of the show.
//!
//! - `path`: a drawing, lines with a colour at each corner;
//! - `shapes`, `text`, `ild`: where drawings come from;
//! - `clip`: a drawing cut by outlines (a surface, its holes, a forbidden
//!   zone);
//! - `trace`: the lines put in order and turned into points, the beam off
//!   between two of them; how many times a second the whole is drawn, so
//!   the user is told before it flickers;
//! - `guard`: the last word before a laser: forbidden zones, and no beam
//!   standing still at full power;
//! - `link`: the thread that drives one laser box, and cuts it when in
//!   doubt; `boxes`: the open boxes.
//!
//! Two coordinate systems, each -1..1 or 0..1 so nothing depends on a box:
//! a **drawing** is in 0..1 across its surface, y down, like a picture; the
//! **field** of a laser is -1..1 on both axes, y up, like the boxes.
//!
//! softlight is no safety device: the laser's key and its emergency stop
//! are. All but `link` and `boxes` is plain computing, on the thread of the
//! caller (the tick, under the application's lock), and never panics.

pub mod boxes;
pub mod clip;
pub mod guard;
pub mod ild;
pub mod link;
pub mod path;
pub mod shapes;
pub mod text;
pub mod trace;

pub use path::{Color, Path, Vertex, XY};
pub use trace::{Point, Scan, Traced, trace};
