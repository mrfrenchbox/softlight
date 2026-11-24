//! A HAP movie open for reading: its index built once, then any frame
//! read and decoded on demand, in any order.
//!
//! Owned by the video player's decoding thread (one reader per video
//! file). Opening reads the movie's index (a few kilobytes to a few
//! megabytes); each frame read is one seek and one read of that frame's
//! bytes, then its decoding (`frame.rs`). Never call it under the
//! application's lock: it waits for the disk.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use crate::atoms::{self, Budget};
use crate::codec::Codec;
use crate::frame::{Frame, decode_frame_into};
use crate::index::FrameIndex;
use crate::{HapError, MAX_ATOMS, container};

/// What a HAP movie holds, to show or plan with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoInfo {
    /// The HAP flavour of the video track.
    pub codec: Codec,
    /// Picture width in pixels (the textures are rounded up to 4).
    pub width: u32,
    /// Picture height in pixels (the textures are rounded up to 4).
    pub height: u32,
    /// Number of frames that can be read.
    pub frame_count: usize,
    /// Length of these frames.
    pub duration: Duration,
    /// Frames lost at the end because the file is cut short (interrupted
    /// copy or recording); 0 for a whole file. To tell the user.
    pub missing_frames: usize,
    /// The file has an edit list that moves the start, delays it, changes
    /// the speed or cuts the video in parts; this crate plays the whole
    /// track instead. To tell the user.
    pub edit_list_ignored: bool,
}

impl VideoInfo {
    /// Average frames per second, to show to the user. Frames may last
    /// different times: to play, ask [`FrameIndex::frame_at`] instead.
    pub fn frame_rate(&self) -> f64 {
        let seconds = self.duration.as_secs_f64();
        if seconds > 0.0 {
            // Frame counts stay far below 2^52: exact as f64.
            self.frame_count as f64 / seconds
        } else {
            0.0
        }
    }
}

/// A HAP movie open for reading, from any `Read + Seek` source.
#[derive(Debug)]
pub struct HapReader<R> {
    source: R,
    info: VideoInfo,
    index: FrameIndex,
    packet: Vec<u8>,
}

impl HapReader<BufReader<File>> {
    /// Opens a `.mov` or `.mp4` file. When the error
    /// [wants ffmpeg](HapError::wants_ffmpeg), the file is simply not HAP.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, HapError> {
        let file = File::open(path).map_err(|e| HapError::io(&e))?;
        Self::new(BufReader::new(file))
    }
}

impl<R: Read + Seek> HapReader<R> {
    /// Reads the movie's index and finds its HAP track.
    pub fn new(mut source: R) -> Result<Self, HapError> {
        let file_len = source
            .seek(SeekFrom::End(0))
            .map_err(|e| HapError::io(&e))?;
        let moov = atoms::read_index(&mut source, file_len)?;
        let track = container::find_track(&moov, &mut Budget::new(MAX_ATOMS))?;
        let index = FrameIndex::build(&track, file_len)?;
        let info = VideoInfo {
            codec: track.codec,
            width: track.width,
            height: track.height,
            frame_count: index.len(),
            duration: index.duration(),
            missing_frames: index.missing_frames(),
            edit_list_ignored: track.edit_list_ignored,
        };
        Ok(Self {
            source,
            info,
            index,
            packet: Vec::new(),
        })
    }

    /// What the movie holds.
    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// Where and when each frame is: find a frame by time here.
    pub fn index(&self) -> &FrameIndex {
        &self.index
    }

    /// Reads a frame's HAP bytes as stored in the file (for
    /// [`crate::decode_frame`] on another thread, say). The slice is valid
    /// until the next read.
    pub fn read_packet(&mut self, frame: usize) -> Result<&[u8], HapError> {
        let count = self.index.len();
        let (offset, size) = self.index.location(frame).ok_or(HapError::NoSuchFrame {
            index: frame,
            count,
        })?;
        let size = usize::try_from(size).map_err(|_| HapError::Truncated)?;
        self.source
            .seek(SeekFrom::Start(offset))
            .map_err(|e| HapError::io(&e))?;
        self.packet.resize(size, 0);
        self.source
            .read_exact(&mut self.packet)
            .map_err(|e| HapError::io(&e))?;
        Ok(&self.packet)
    }

    /// Reads and decodes a frame. A frame fails alone: damaged, or of
    /// size 0 in the file (dropped by the recorder), it leaves the others
    /// readable; show the previous picture in its place.
    pub fn read_frame(&mut self, frame: usize) -> Result<Frame, HapError> {
        let mut decoded = Frame::default();
        self.read_frame_into(frame, &mut decoded)?;
        Ok(decoded)
    }

    /// Reads and decodes a frame into `into`, whose buffers are reused
    /// (the way to read frame after frame without allocating). On error
    /// `into` is left empty ([`Frame::is_empty`]: nothing to upload); show
    /// the previous picture in its place.
    pub fn read_frame_into(&mut self, frame: usize, into: &mut Frame) -> Result<(), HapError> {
        let VideoInfo {
            codec,
            width,
            height,
            ..
        } = self.info;
        match self.read_packet(frame) {
            Ok(packet) => decode_frame_into(packet, codec, width, height, into),
            Err(error) => {
                into.clear();
                Err(error)
            }
        }
    }

    /// Gives the source back.
    pub fn into_inner(self) -> R {
        self.source
    }
}
