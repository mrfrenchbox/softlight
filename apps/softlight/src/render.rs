//! Picture sizes and small colour helpers. Pictures themselves are drawn
//! by ISF shaders on the graphics card (see `gpu_programs` and `layers`).

/// How finely surface pictures are computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    Draft,
    Sharp,
    High,
}

impl Quality {
    pub const ALL: [Self; 3] = [Self::Draft, Self::Sharp, Self::High];

    #[must_use]
    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::Draft => (640, 360),
            Self::Sharp => (1280, 720),
            Self::High => (1920, 1080),
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Draft => "Légère",
            Self::Sharp => "Nette",
            Self::High => "Full HD",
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
