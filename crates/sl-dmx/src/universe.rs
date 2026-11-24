//! A single DMX512 universe worth of slot values.
//!
//! A `DmxFrame` is 512 bytes held inline, never on the heap: copying one
//! is a plain memory copy and nothing here allocates. The window's thread
//! fills one per universe on each of its frames (`sl_show::render`); the
//! output threads read them through shared `Frames` (`sl-engine`) and
//! pass them to the packet writers and the USB drivers.

/// Number of slots (channels) in one DMX512 universe, as carried in packet headers.
pub const DMX_SLOT_COUNT: u16 = 512;

/// Number of slots (channels) in one DMX512 universe, for indexing.
pub const DMX_SLOTS: usize = DMX_SLOT_COUNT as usize;

/// The 512 slot values of one universe, without the start code.
///
/// Channels are addressed 1 to 512, as on a lighting console. Out-of-range
/// channels are rejected instead of being silently ignored.
#[derive(Clone, PartialEq, Eq)]
pub struct DmxFrame {
    /// Slot values, index 0 for channel 1.
    slots: [u8; DMX_SLOTS],
}

/// A channel number outside 1..=512 was used; it carries that number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelOutOfRange(pub u16);

impl std::fmt::Display for ChannelOutOfRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DMX channel {} is outside 1..=512", self.0)
    }
}

impl std::error::Error for ChannelOutOfRange {}

/// More than 512 slot values were given for one universe; it carries how
/// many were given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooManySlots(pub usize);

impl std::fmt::Display for TooManySlots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} slot values do not fit in one 512-slot universe",
            self.0
        )
    }
}

impl std::error::Error for TooManySlots {}

impl DmxFrame {
    /// A frame with every slot at zero.
    #[must_use]
    pub const fn blackout() -> Self {
        Self {
            slots: [0; DMX_SLOTS],
        }
    }

    /// A frame whose first channels take `values` (channel 1 first) and
    /// whose remaining channels are zero. Fails if more than 512 values are given.
    pub fn from_leading_slots(values: &[u8]) -> Result<Self, TooManySlots> {
        let mut slots = [0; DMX_SLOTS];
        slots
            .get_mut(..values.len())
            .ok_or(TooManySlots(values.len()))?
            .copy_from_slice(values);
        Ok(Self { slots })
    }

    /// Value of a channel (1..=512).
    pub fn get(&self, channel: u16) -> Result<u8, ChannelOutOfRange> {
        let index = Self::index(channel)?;
        Ok(self.slots[index])
    }

    /// Returns a copy of this frame with one channel (1..=512) changed.
    pub fn with(&self, channel: u16, value: u8) -> Result<Self, ChannelOutOfRange> {
        let index = Self::index(channel)?;
        let mut next = self.clone();
        next.slots[index] = value;
        Ok(next)
    }

    /// Sets a channel (1..=512) in place, without copying the frame: for
    /// code that runs every frame (the renderer on the window's thread,
    /// the output threads), where a copy per channel would be wasted.
    /// Elsewhere prefer [`DmxFrame::with`], which leaves the original as it is.
    pub fn set(&mut self, channel: u16, value: u8) -> Result<(), ChannelOutOfRange> {
        let index = Self::index(channel)?;
        self.slots[index] = value;
        Ok(())
    }

    /// All 512 slots, channel 1 first.
    #[must_use]
    pub const fn slots(&self) -> &[u8; DMX_SLOTS] {
        &self.slots
    }

    /// Where a channel (1..=512) sits in `slots`: channel 1 at index 0.
    fn index(channel: u16) -> Result<usize, ChannelOutOfRange> {
        let index = usize::from(channel)
            .checked_sub(1)
            .filter(|i| *i < DMX_SLOTS)
            .ok_or(ChannelOutOfRange(channel))?;
        Ok(index)
    }
}

impl Default for DmxFrame {
    fn default() -> Self {
        Self::blackout()
    }
}

impl std::fmt::Debug for DmxFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Only a count: 512 numbers would bury logs and test failures.
        let active = self.slots.iter().filter(|v| **v != 0).count();
        f.debug_struct("DmxFrame")
            .field("non_zero_slots", &active)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blackout_has_all_slots_at_zero() {
        let frame = DmxFrame::blackout();
        assert!(frame.slots().iter().all(|v| *v == 0));
    }

    #[test]
    fn channels_are_numbered_from_one() {
        let frame = DmxFrame::blackout()
            .with(1, 255)
            .and_then(|f| f.with(512, 7));
        let frame = frame.expect("valid channels");
        assert_eq!(frame.slots()[0], 255);
        assert_eq!(frame.slots()[511], 7);
        assert_eq!(frame.get(1), Ok(255));
        assert_eq!(frame.get(512), Ok(7));
    }

    #[test]
    fn with_leaves_the_original_untouched() {
        let original = DmxFrame::blackout();
        let changed = original.with(10, 99).expect("valid channel");
        assert_eq!(original.get(10), Ok(0));
        assert_eq!(changed.get(10), Ok(99));
    }

    #[test]
    fn leading_slots_fill_the_first_channels_only() {
        let frame = DmxFrame::from_leading_slots(&[1, 2, 3]).unwrap();
        assert_eq!(frame.get(1), Ok(1));
        assert_eq!(frame.get(3), Ok(3));
        assert_eq!(frame.get(4), Ok(0));
        assert_eq!(DmxFrame::from_leading_slots(&[]), Ok(DmxFrame::blackout()));
        assert!(DmxFrame::from_leading_slots(&[7; 512]).is_ok());
        assert_eq!(
            DmxFrame::from_leading_slots(&[0; 513]),
            Err(TooManySlots(513))
        );
    }

    #[test]
    fn set_changes_the_frame_in_place() {
        let mut frame = DmxFrame::default();
        frame.set(200, 42).unwrap();
        assert_eq!(frame.get(200), Ok(42));
        assert_eq!(format!("{frame:?}"), "DmxFrame { non_zero_slots: 1 }");
    }

    #[test]
    fn channel_zero_and_513_are_rejected() {
        let mut frame = DmxFrame::blackout();
        assert_eq!(frame.get(0), Err(ChannelOutOfRange(0)));
        assert_eq!(frame.get(513), Err(ChannelOutOfRange(513)));
        assert_eq!(frame.set(513, 1), Err(ChannelOutOfRange(513)));
        assert!(frame.with(0, 1).is_err());
    }
}
