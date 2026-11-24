//! The HAP flavours (one per sample-description code of a QuickTime
//! track) and the GPU texture formats their frames carry.
//!
//! Pure tables, used when a video is opened (`container.rs`) and when each
//! frame is decoded (`frame.rs`, `rgba.rs`), on the player's thread.

/// Width and height of one compressed block, in pixels.
pub const BLOCK_SIDE: u32 = 4;

/// One HAP flavour, named by the four-letter code of the track's sample
/// description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codec {
    /// `Hap1`: colour without alpha, one BC1 (DXT1) texture.
    Hap,
    /// `Hap5`: colour and alpha, one BC3 (DXT5) texture.
    HapAlpha,
    /// `HapY`: higher-quality colour, one BC3 texture holding scaled YCoCg.
    HapQ,
    /// `HapM`: HAP Q colour plus a separate BC4 alpha texture.
    HapQAlpha,
    /// `HapA`: alpha only (a matte), one BC4 texture.
    HapAlphaOnly,
    /// `Hap7`: HAP R, colour and alpha in one BC7 texture.
    HapR,
}

impl Codec {
    /// Every flavour this crate reads.
    pub const ALL: [Self; 6] = [
        Self::Hap,
        Self::HapAlpha,
        Self::HapQ,
        Self::HapQAlpha,
        Self::HapAlphaOnly,
        Self::HapR,
    ];

    /// The flavour of a sample-description code, if it is a HAP one this
    /// crate reads.
    pub fn from_fourcc(code: [u8; 4]) -> Option<Self> {
        Self::ALL.into_iter().find(|codec| codec.fourcc() == code)
    }

    /// The sample-description code written in the file.
    pub fn fourcc(self) -> [u8; 4] {
        match self {
            Self::Hap => *b"Hap1",
            Self::HapAlpha => *b"Hap5",
            Self::HapQ => *b"HapY",
            Self::HapQAlpha => *b"HapM",
            Self::HapAlphaOnly => *b"HapA",
            Self::HapR => *b"Hap7",
        }
    }

    /// The name shown to the user.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hap => "HAP",
            Self::HapAlpha => "HAP Alpha",
            Self::HapQ => "HAP Q",
            Self::HapQAlpha => "HAP Q Alpha",
            Self::HapAlphaOnly => "HAP Alpha seule",
            Self::HapR => "HAP R",
        }
    }

    /// The textures of one frame, in the order [`crate::Frame::textures`]
    /// gives them: colour first, then the separate alpha of HAP Q Alpha.
    pub fn textures(self) -> &'static [TextureFormat] {
        match self {
            Self::Hap => &[TextureFormat::Bc1],
            Self::HapAlpha => &[TextureFormat::Bc3],
            Self::HapQ => &[TextureFormat::Bc3YCoCg],
            Self::HapQAlpha => &[TextureFormat::Bc3YCoCg, TextureFormat::Bc4],
            Self::HapAlphaOnly => &[TextureFormat::Bc4],
            Self::HapR => &[TextureFormat::Bc7],
        }
    }

    /// True when frames carry a transparency the player should keep.
    pub fn has_alpha(self) -> bool {
        !matches!(self, Self::Hap | Self::HapQ)
    }
}

/// A sample-description code that is HAP, but a flavour this crate does
/// not read, with the words naming it to the user.
pub(crate) fn unsupported_hap(code: [u8; 4]) -> Option<&'static str> {
    match &code {
        b"HapH" => Some("le HAP HDR"),
        _ => None,
    }
}

/// The GPU block-compression format of one texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextureFormat {
    /// BC1 (DXT1), 8 bytes per block. HAP uses it for colour only: the
    /// alpha the GPU gives must be ignored (taken as 1).
    Bc1,
    /// BC3 (DXT5), 16 bytes per block, straight (not premultiplied) alpha.
    Bc3,
    /// BC3 (DXT5) whose channels hold scaled YCoCg, not RGBA: red = Co,
    /// green = Cg, blue = scale, alpha = Y. See the crate documentation
    /// for the conversion to RGB.
    Bc3YCoCg,
    /// BC4 (RGTC1), 8 bytes per block, one channel: the alpha.
    Bc4,
    /// BC7 (BPTC), 16 bytes per block, RGBA.
    Bc7,
}

impl TextureFormat {
    /// Bytes of one 4 × 4 block.
    pub fn block_bytes(self) -> usize {
        match self {
            Self::Bc1 | Self::Bc4 => 8,
            Self::Bc3 | Self::Bc3YCoCg | Self::Bc7 => 16,
        }
    }

    /// Bytes of a whole texture for a picture of this size (each side
    /// rounded up to whole blocks). The caller keeps the size within
    /// [`crate::MAX_DIMENSION`], so this cannot overflow.
    pub fn texture_bytes(self, width: u32, height: u32) -> usize {
        blocks(width) * blocks(height) * self.block_bytes()
    }

    /// The low half of a HAP section type naming this format.
    pub(crate) fn section_code(self) -> u8 {
        match self {
            Self::Bc1 => 0x0B,
            Self::Bc3 => 0x0E,
            Self::Bc3YCoCg => 0x0F,
            Self::Bc4 => 0x01,
            Self::Bc7 => 0x0C,
        }
    }
}

/// Blocks needed to cover `pixels` pixels.
pub(crate) fn blocks(pixels: u32) -> usize {
    usize::try_from(pixels.div_ceil(BLOCK_SIDE)).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flavour_is_found_back_from_its_code() {
        for codec in Codec::ALL {
            assert_eq!(Codec::from_fourcc(codec.fourcc()), Some(codec));
        }
        assert_eq!(Codec::from_fourcc(*b"avc1"), None);
        assert_eq!(Codec::from_fourcc(*b"HapH"), None);
        assert_eq!(unsupported_hap(*b"HapH"), Some("le HAP HDR"));
        assert_eq!(unsupported_hap(*b"Hap1"), None);
    }

    #[test]
    fn hap_q_alpha_has_a_colour_and_an_alpha_texture() {
        assert_eq!(
            Codec::HapQAlpha.textures(),
            &[TextureFormat::Bc3YCoCg, TextureFormat::Bc4]
        );
        assert!(Codec::HapQAlpha.has_alpha());
        assert!(!Codec::HapQ.has_alpha());
        assert!(!Codec::Hap.has_alpha());
        assert!(Codec::HapAlphaOnly.has_alpha());
    }

    #[test]
    fn texture_sizes_round_each_side_up_to_whole_blocks() {
        assert_eq!(TextureFormat::Bc1.texture_bytes(64, 48), 16 * 12 * 8);
        assert_eq!(TextureFormat::Bc3.texture_bytes(64, 48), 16 * 12 * 16);
        // 1918 x 1081 needs 480 x 271 blocks.
        assert_eq!(TextureFormat::Bc4.texture_bytes(1918, 1081), 480 * 271 * 8);
        assert_eq!(TextureFormat::Bc7.texture_bytes(1, 1), 16);
        assert_eq!(
            TextureFormat::Bc3.texture_bytes(8192, 8192),
            2048 * 2048 * 16
        );
    }
}
