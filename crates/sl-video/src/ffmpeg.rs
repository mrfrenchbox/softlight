//! Videos read through the `ffmpeg` program: every format but HAP. The
//! parts, from the file to the picture:
//!
//! - `program`: finding `ffmpeg`, starting it only on a local file;
//! - `probe`: what a file is, from `ffmpeg`'s own description of it;
//! - `plan`: which runs of pictures are being decoded (pure rules);
//! - `args`: what the process of a run is told (pure);
//! - `segment`: a run going on, its process and reading thread;
//! - `pipe`: what comes back from a process;
//! - `decoder`: a video being played, made of runs;
//! - `convert`: making a HAP copy of a video.
//!
//! Every process and every wait is on a decoder's own threads.

pub mod convert;
pub mod program;

mod args;
mod decoder;
pub(crate) mod pipe;
mod plan;
pub(crate) mod probe;
mod segment;

pub use decoder::{FfmpegDecoder, can_ping_pong};
