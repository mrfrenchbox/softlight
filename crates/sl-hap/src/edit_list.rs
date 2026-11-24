//! A track's edit list (`elst`): which part of the track is shown, when
//! and how fast. This crate plays the whole track and does not apply it;
//! this module only says whether applying it would have changed what is
//! seen, so that the player can tell the user.
//!
//! Called by `container.rs`, once per video opened, on the player's
//! thread. No allocation.

use crate::atoms::{be_u32, be_u64};

/// Bytes of version, flags and entry count before the entries.
const HEADER: usize = 8;
/// Playing at the speed of the track, as a 16.16 fixed-point number.
const NORMAL_RATE: u32 = 0x0001_0000;

/// True when the list does more than show the track from its first frame
/// at its own speed: a later start, an empty edit (a delay before the
/// first frame), several edits, another speed, or a list that cannot be
/// read. A single edit that only shortens the end is not noticed.
pub(crate) fn changes_the_video(elst: &[u8]) -> bool {
    match elst.get(4..HEADER).map(be_u32) {
        Some(0) => false,
        Some(1) => !shows_everything(elst).unwrap_or(false),
        _ => true,
    }
}

/// Whether the only edit of the list starts with the track, at its speed;
/// `None` when the list is cut or of an unknown version.
fn shows_everything(elst: &[u8]) -> Option<bool> {
    let entry = elst.get(HEADER..)?;
    // Version 0: duration and media time on 4 bytes; version 1: on 8.
    let (media_time, rate) = match elst.first()? {
        0 => (
            u64::from(be_u32(entry.get(4..8)?)),
            be_u32(entry.get(8..12)?),
        ),
        1 => (be_u64(entry.get(8..16)?), be_u32(entry.get(16..20)?)),
        _ => return None,
    };
    Some(media_time == 0 && rate == NORMAL_RATE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A version 0 list of (duration, media time, rate) edits.
    fn list(edits: &[(u32, i32, u32)]) -> Vec<u8> {
        let mut bytes = vec![0, 0, 0, 0];
        bytes.extend(u32::try_from(edits.len()).unwrap().to_be_bytes());
        for (duration, media_time, rate) in edits {
            bytes.extend(duration.to_be_bytes());
            bytes.extend(media_time.to_be_bytes());
            bytes.extend(rate.to_be_bytes());
        }
        bytes
    }

    /// A version 1 list of one edit.
    fn long_list(media_time: i64, rate: u32) -> Vec<u8> {
        let mut bytes = vec![1, 0, 0, 0, 0, 0, 0, 1];
        bytes.extend(400u64.to_be_bytes());
        bytes.extend(media_time.to_be_bytes());
        bytes.extend(rate.to_be_bytes());
        bytes
    }

    #[test]
    fn the_whole_track_at_its_speed_changes_nothing() {
        assert!(!changes_the_video(&list(&[])));
        assert!(!changes_the_video(&list(&[(400, 0, NORMAL_RATE)])));
        assert!(!changes_the_video(&long_list(0, NORMAL_RATE)));
    }

    #[test]
    fn a_later_start_an_empty_edit_a_speed_or_several_edits_change_it() {
        assert!(changes_the_video(&list(&[(400, 1, NORMAL_RATE)])));
        assert!(changes_the_video(&list(&[(400, -1, NORMAL_RATE)])));
        assert!(changes_the_video(&list(&[(400, 0, 0x0002_0000)])));
        assert!(changes_the_video(&list(&[(400, 0, 0)])));
        let delayed = [(200, -1, NORMAL_RATE), (400, 0, NORMAL_RATE)];
        assert!(changes_the_video(&list(&delayed)));
        assert!(changes_the_video(&long_list(7, NORMAL_RATE)));
        assert!(changes_the_video(&long_list(-1, NORMAL_RATE)));
    }

    #[test]
    fn a_list_that_cannot_be_read_counts_as_changing_it() {
        let whole = list(&[(400, 0, NORMAL_RATE)]);
        for len in 0..whole.len() {
            assert!(changes_the_video(&whole[..len]), "{len}");
        }
        let mut unknown = whole;
        unknown[0] = 2;
        assert!(changes_the_video(&unknown));
        let mut many = list(&[]);
        many[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(changes_the_video(&many));
    }
}
