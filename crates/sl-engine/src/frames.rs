//! What the output thread sends: the level of every channel of every
//! universe, and which channels are intensities (so the emergency
//! blackout can cut the light without moving the moving heads), with what
//! each is cut to: 0, but for a laser's shutter that closes elsewhere.
//!
//! Built on the window's thread on each of its frames (`sl_show::render`,
//! plus the dark copies of removed destinations in
//! `apps/softlight/src/dmx_output.rs`), then shared through one `Arc` with
//! the network thread and every USB box's thread, which read it each DMX
//! frame. Reading never allocates; `blacked_out_into` runs on those
//! threads every frame while the blackout is on (and on the window's for
//! the dark copies).

use sl_dmx::{DMX_SLOTS, DmxFrame};

/// Words of a 512-bit channel mask.
const MASK_WORDS: usize = DMX_SLOTS / 64;

/// A set of channels (1..=512) of one universe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChannelMask([u64; MASK_WORDS]);

impl ChannelMask {
    /// Adds a channel; channels outside 1..=512 are ignored.
    pub fn insert(&mut self, channel: u16) {
        if let Some((word, bit)) = position(channel) {
            self.0[word] |= 1 << bit;
        }
    }

    /// Whether a channel is in the set; channels outside 1..=512 never are.
    #[must_use]
    pub fn contains(&self, channel: u16) -> bool {
        position(channel).is_some_and(|(word, bit)| self.0[word] & (1 << bit) != 0)
    }
}

/// The word and bit holding a channel (1..=512): channel 1 is bit 0 of
/// word 0, channel 65 bit 0 of word 1. `None` outside the universe.
fn position(channel: u16) -> Option<(usize, u32)> {
    let index = usize::from(channel.checked_sub(1)?);
    (index < DMX_SLOTS).then(|| (index / 64, u32::try_from(index % 64).unwrap_or(0)))
}

/// One universe as the show computed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UniverseFrame {
    /// softlight's universe number (1, 2, 3…), which routes refer to.
    pub universe: u16,
    /// The 512 levels to send, master already applied.
    pub levels: DmxFrame,
    /// Channels that carry an intensity: the ones the blackout cuts.
    pub intensities: ChannelMask,
    /// What the blackout sends on those channels: 0, unless the show says
    /// otherwise (a laser's shutter may close at another value).
    pub cut: DmxFrame,
}

impl UniverseFrame {
    /// A universe with every level at 0 and no intensity channel.
    #[must_use]
    pub fn new(universe: u16) -> Self {
        Self { universe, levels: DmxFrame::default(), intensities: ChannelMask::default(), cut: DmxFrame::default() }
    }

    /// The levels with every intensity channel cut (`cut`: zero, for
    /// almost all of them), written into `out` (no allocation).
    pub fn blacked_out_into(&self, out: &mut DmxFrame) {
        out.clone_from(&self.levels);
        for channel in 1..=sl_dmx::DMX_SLOT_COUNT {
            if self.intensities.contains(channel) {
                // `channel` is within 1..=512, so neither can fail.
                let _ = out.set(channel, self.cut.get(channel).unwrap_or(0));
            }
        }
    }
}

/// Every universe of one moment of the show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frames {
    /// The universes the show gives levels for. A routed universe missing
    /// here is sent dark.
    pub universes: Vec<UniverseFrame>,
}

impl Frames {
    /// The universe with this number, if the show gives it levels. A
    /// linear search, made per route and per DMX frame: a show has a
    /// handful of universes.
    #[must_use]
    pub fn universe(&self, universe: u16) -> Option<&UniverseFrame> {
        self.universes.iter().find(|u| u.universe == universe)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mask_holds_channels_one_to_512() {
        let mut mask = ChannelMask::default();
        for c in [1, 64, 65, 512] {
            mask.insert(c);
        }
        mask.insert(0);
        mask.insert(513);
        assert!(mask.contains(1) && mask.contains(64) && mask.contains(65) && mask.contains(512));
        assert!(!mask.contains(2) && !mask.contains(0) && !mask.contains(513));
    }

    #[test]
    fn a_blackout_cuts_intensities_only() {
        let mut u = UniverseFrame::new(1);
        u.levels.set(1, 255).unwrap(); // dimmer
        u.levels.set(2, 128).unwrap(); // pan
        u.intensities.insert(1);
        let mut out = DmxFrame::default();
        u.blacked_out_into(&mut out);
        assert_eq!(out.get(1), Ok(0));
        assert_eq!(out.get(2), Ok(128), "the moving head does not move");
    }

    #[test]
    fn a_blackout_sends_a_channel_where_it_is_cut() {
        let mut u = UniverseFrame::new(1);
        u.levels.set(5, 255).unwrap(); // a shutter, open
        u.levels.set(6, 90).unwrap(); // a pattern
        u.intensities.insert(5);
        u.cut.set(5, 20).unwrap(); // closed there
        u.cut.set(6, 7).unwrap(); // not a channel the blackout cuts
        let mut out = DmxFrame::default();
        u.blacked_out_into(&mut out);
        assert_eq!(out.get(5), Ok(20));
        assert_eq!(out.get(6), Ok(90));
    }

    #[test]
    fn universes_are_found_by_number() {
        let frames = Frames { universes: vec![UniverseFrame::new(3), UniverseFrame::new(1)] };
        assert!(frames.universe(1).is_some());
        assert!(frames.universe(2).is_none());
    }
}
