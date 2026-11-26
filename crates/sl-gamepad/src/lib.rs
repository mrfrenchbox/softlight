//! softlight's gamepads, without any window: PlayStation (DualSense,
//! DualShock 4), Xbox and generic pads, several at once, plugged and
//! unplugged at any time, on Windows and macOS.
//!
//! - `hub`: the background threads and the bounded queue the application
//!   drains at each tick.
//! - `system`: pads through the system's game controller layer (gilrs).
//! - `hid` and `sony`: Sony pads read directly as HID devices, byte by
//!   byte, when the system layer does not show them well.
//! - `pad`: buttons, sticks, triggers and changes, in softlight's names.
//! - `tracker`: the pads connected and where each one is, with the edges
//!   (pressed, let go, gone) a show needs.
//! - `dead_zone`: sticks and triggers at rest read zero.
//!
//! Used by the application's `pads` module; nothing here knows the show.

pub mod dead_zone;
pub mod hid;
pub mod hub;
pub mod pad;
pub mod sony;
pub mod system;
pub mod tracker;

pub use hub::Hub;
pub use pad::{Axis, Button, Change, Incoming, PadId, PadInfo, PadState, Source, Stick, Trigger};
pub use tracker::{Edge, Pad, Tracker};
