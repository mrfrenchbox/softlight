//! Picture sizes and small colour helpers. Pictures themselves are drawn
//! by ISF shaders on the graphics card (see `gpu_programs` and `layers`).
//!
//! `Quality` is the show's `render_quality`, chosen in the output
//! inspector. `Layers::update` reads it every frame; a change makes every
//! surface's textures again at the next frame. Videos are decoded at its
//! size at most.

/// How finely surface pictures are computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// 640 × 360 pixels per surface.
    Draft,
    /// 1280 × 720 pixels per surface: every show starts with it.
    Sharp,
    /// 1920 × 1080 pixels per surface.
    High,
    /// 3840 × 2160 pixels per surface: for 4K videos on 4K outputs.
    Uhd,
}

impl Quality {
    /// Every quality, in the order offered.
    pub const ALL: [Self; 4] = [Self::Draft, Self::Sharp, Self::High, Self::Uhd];

    /// Width and height of each surface's picture, in pixels.
    #[must_use]
    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::Draft => (640, 360),
            Self::Sharp => (1280, 720),
            Self::High => (1920, 1080),
            Self::Uhd => (3840, 2160),
        }
    }

    /// Name shown to the user.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Légère",
            Self::Sharp => "Nette",
            Self::High => "Full HD",
            Self::Uhd => "4K",
        }
    }
}

/// Converts a 0..1 component to a byte.
#[must_use]
pub fn byte(c: f32) -> u8 {
    // Clamped to 0..=255 before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    b
}
