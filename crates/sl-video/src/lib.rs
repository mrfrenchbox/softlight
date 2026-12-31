//! softlight's video player engine, without interface nor graphics card:
//! where a video is (`Playhead`, pure maths driven by the show's tick),
//! and the decoders that give its pictures (`Decoder`): softlight's own
//! for HAP (`sl-hap`), the `ffmpeg` program for everything else.
//!
//! Who calls it: `apps/softlight`. The show's tick moves the playheads
//! (about every 20 ms, also while the window is hidden); the window's
//! thread asks each decoder for its picture once per frame and never
//! waits; everything slow (disk, processes, decompression) is on threads
//! made here.
//!
//! # Use
//!
//! ```
//! use sl_video::{Decoder, Mode, Options, Pace, Player, Playhead, Span, Want};
//!
//! // The playhead, moved by the show's tick.
//! let span = Span::of(Some(12.0), 0.25, 0.75);
//! let head = Playhead::start(span);
//! let pace = Pace::Speed(1.5);
//! let head = head.advance(pace.step(span, Mode::PingPong, 0.020, 0.0), span, Mode::PingPong);
//! assert!((head.time - 3.03).abs() < 1e-9);
//!
//! // The pictures, asked for once per frame.
//! let mut player = Player::open("clip.mov".into(), Options::default());
//! let want = Want { head, span, mode: Mode::PingPong, rate: 1.5, limit: (1920, 1080) };
//! let _picture = player.request(&want);
//! ```
//!
//! # HAP or ffmpeg
//!
//! HAP files are read by softlight: any picture of the file costs the
//! same, so every speed, loop and ping-pong is smooth, even in 4K. Other
//! files go through `ffmpeg`, with the same settings: a jump takes a
//! moment (a process starts), hidden as much as can be by starting it
//! ahead; short parts are kept in memory; the way back of a ping-pong
//! needs memory (`can_ping_pong`).
//!
//! # Cameras
//!
//! A camera or a capture card has no playhead: a `LiveReader` gives its
//! newest picture, and finds it again when it was unplugged (`live`).
//!
//! # Limits
//!
//! Files, and what `ffmpeg` says of them, are outside data: every size,
//! count, line and number is bounded (`sl_hap`'s limits, `ffmpeg::pipe`).
//! Bad input gives a reason in French, never a panic. Sound is
//! read apart, by `sl-audio`.

mod clip;
mod colors;
mod decoder;
mod ffmpeg;
mod hap;
mod live;
mod picture;
mod playhead;
mod prober;
mod smooth;

pub use clip::{ClipInfo, Rate, Reader};
pub use colors::{Matrix, YuvColors};
pub use decoder::{Decoder, Failure, Options, Player, Status, Want};
pub use ffmpeg::can_ping_pong;
pub use ffmpeg::convert;
pub use ffmpeg::program::{self, find_ffmpeg};
pub use live::{Count as LiveCount, Device as LiveDevice, LiveReader, LiveStatus, Wanted as WantedDevice, Way as LiveWay, devices as live_devices};
pub use picture::{Picture, Pixels, Pool, yuv420_bytes};
pub use playhead::{MAX_SPEED, Mode, Pace, Playhead, Span};
pub use prober::{Found, Prober};
pub use smooth::SmoothClock;
