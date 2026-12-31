//! What Spout's programs write for one another in named memory: the list of
//! the senders' names, and what each says of its picture. Bytes in, bytes
//! out: read from other programs, nothing in them is trusted. Tested on
//! every system.

/// The memory that holds the names of the senders.
pub const NAMES: &str = "SpoutSenderNames";
/// The memory that holds the name a receiver takes when none is chosen.
pub const ACTIVE: &str = "ActiveSenderName";
/// Bytes of a name, its zero included.
pub const NAME: usize = 256;
/// Names the list holds when softlight is the first to make it, as the
/// Spout SDK does.
pub const SENDERS: usize = 64;
/// Bytes of `Info` in memory.
pub const INFO: usize = 280;

/// A name as it is written: bytes of the system's code page, never empty,
/// without a zero.
pub type Name = Vec<u8>;

/// The bytes up to the first zero.
pub fn text(bytes: &[u8]) -> &[u8] {
    bytes.split(|b| *b == 0).next().unwrap_or_default()
}

/// The names in the list: they follow one another, the first empty one ends
/// it.
pub fn names(list: &[u8]) -> Vec<Name> {
    list.as_chunks::<NAME>().0.iter().map(|slot| text(slot).to_vec()).take_while(|name| !name.is_empty()).collect()
}

/// A list of `room` bytes with these names, in order as the Spout SDK keeps
/// them, those that do not fit left out.
pub fn list_of(mut names: Vec<Name>, room: usize) -> Vec<u8> {
    names.sort();
    names.dedup();
    let mut list = vec![0; room];
    for (slot, name) in list.as_chunks_mut::<NAME>().0.iter_mut().zip(&names) {
        // The last byte stays a zero.
        let taken = &name[..name.len().min(NAME - 1)];
        slot[..taken.len()].copy_from_slice(taken);
    }
    list
}

/// What a sender says of its picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Info {
    /// The shared texture, as the graphics system names it.
    pub handle: u32,
    pub size: (u32, u32),
    /// Its pixels, as Direct3D numbers them (`DXGI_FORMAT`).
    pub format: u32,
}

impl Info {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let number = |at: usize| bytes.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes);
        Some(Self { handle: number(0)?, size: (number(4)?, number(8)?), format: number(12)? })
    }

    /// As it is written, with the program's path (`from`) as the Spout SDK
    /// puts it: wide characters.
    pub fn written(&self, from: &str) -> [u8; INFO] {
        let mut bytes = [0; INFO];
        for (at, number) in [self.handle, self.size.0, self.size.1, self.format].into_iter().enumerate() {
            bytes[at * 4..][..4].copy_from_slice(&number.to_le_bytes());
        }
        // 128 wide characters, the last one a zero.
        for (at, wide) in from.encode_utf16().take(127).enumerate() {
            bytes[20 + at * 2..][..2].copy_from_slice(&wide.to_le_bytes());
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_comes_back_as_it_was_written_in_order() {
        let list = list_of(vec![b"softlight - Face".to_vec(), b"Arena".to_vec(), b"Arena".to_vec()], SENDERS * NAME);
        assert_eq!(list.len(), SENDERS * NAME);
        assert_eq!(names(&list), [b"Arena".to_vec(), b"softlight - Face".to_vec()]);
        assert_eq!(&list[..6], b"Arena\0");
    }

    #[test]
    fn a_damaged_list_is_read_without_harm() {
        assert!(names(&[]).is_empty());
        // No zero anywhere, and an odd length.
        assert_eq!(names(&[b'a'; NAME + 7]), [vec![b'a'; NAME]]);
        let long = list_of(vec![vec![b'x'; 999], b"y".to_vec()], NAME);
        assert_eq!(names(&long), [vec![b'x'; NAME - 1]], "cut, and no room for the next one");
    }

    #[test]
    fn a_sender_s_block_is_the_one_of_the_spout_sdk() {
        let info = Info { handle: 0xC000_1234, size: (1920, 1080), format: 87 };
        let bytes = info.written("C:\\softlight.exe");
        assert_eq!(bytes[..16], [0x34, 0x12, 0, 0xC0, 0x80, 7, 0, 0, 0x38, 4, 0, 0, 87, 0, 0, 0]);
        assert_eq!(bytes[16..24], [0, 0, 0, 0, b'C', 0, b':', 0], "usage, then the path");
        assert_eq!(bytes[276..], [0; 4], "no partner");
        assert_eq!(Info::read(&bytes), Some(info));
        assert_eq!(Info::read(&bytes[..15]), None);
        assert_eq!(info.written(&"é".repeat(400))[274..], [0; 6], "a long path is cut");
    }
}
