//! What the numbers of a YUV picture mean, and the arithmetic that turns
//! them into RGB: which standard (`Matrix`), which range of values, where
//! the colour samples sit. ffmpeg hands softlight the planes of a video as
//! they are decoded, untouched; the graphics card does the conversion.
//!
//! `YuvColors::to_rgb` gives that conversion as numbers, read once per
//! picture by `apps/softlight` (`layers/video.rs`) for its shader and by
//! the tests that check the shader. Pure functions, any thread.

/// The standard that says how much each primary weighs in the luma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Matrix {
    /// BT.601, the standard of SD video. Also what ffmpeg takes when a
    /// file does not say, so what softlight takes too.
    #[default]
    Bt601,
    /// BT.709, the standard of HD video.
    Bt709,
    /// BT.2020, the standard of UHD video.
    Bt2020,
}

impl Matrix {
    /// The matrix ffmpeg names `name` in a stream's description
    /// (`smpte170m`, `bt709`…).
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "bt709" => Some(Self::Bt709),
            "bt470bg" | "smpte170m" | "fcc" => Some(Self::Bt601),
            "bt2020nc" | "bt2020c" => Some(Self::Bt2020),
            _ => None,
        }
    }

    /// How much red and blue weigh in the luma (green is the rest).
    const fn red_and_blue(self) -> (f32, f32) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
            Self::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// How to read the values of a YUV picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct YuvColors {
    /// The standard.
    pub matrix: Matrix,
    /// Values go from 0 to 255 ("pc"), instead of 16 to 235 for the luma
    /// and 16 to 240 for the colours ("tv").
    pub full_range: bool,
    /// The colour samples sit on the left of each pair of pixels (H.264
    /// and most video), instead of between the two (JPEG).
    pub left_sited: bool,
}

impl YuvColors {
    /// The conversion, for values read as 0 to 1 (a byte over 255): one
    /// row per colour, red, green, blue, each `[y, u, v, constant]`, so
    /// that red = y × Y + u × U + v × V + constant. The result may leave
    /// 0 to 1; it is cut there.
    #[must_use]
    pub fn to_rgb(self) -> [[f32; 4]; 3] {
        let (luma_low, luma, chroma) = if self.full_range {
            (0.0, 1.0, 1.0)
        } else {
            (16.0 / 255.0, 255.0 / 219.0, 255.0 / 224.0)
        };
        let (red, blue) = self.matrix.red_and_blue();
        let green = 1.0 - red - blue;
        let red_v = 2.0 * (1.0 - red) * chroma;
        let blue_u = 2.0 * (1.0 - blue) * chroma;
        let green_u = -blue_u * blue / green;
        let green_v = -red_v * red / green;
        let row = |u: f32, v: f32| {
            let middle = 128.0 / 255.0;
            [luma, u, v, -luma * luma_low - (u + v) * middle]
        };
        [row(0.0, red_v), row(green_u, green_v), row(blue_u, 0.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One pixel converted on the processor, in 0 to 255.
    fn rgb(colors: YuvColors, [y, u, v]: [u8; 3]) -> [f32; 3] {
        let unit = |c: u8| f32::from(c) / 255.0;
        colors.to_rgb().map(|[a, b, c, d]| {
            let value = a * unit(y) + b * unit(u) + c * unit(v) + d;
            value.clamp(0.0, 1.0) * 255.0
        })
    }

    fn near(got: [f32; 3], want: [f32; 3]) {
        let close = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1.2);
        assert!(close, "{got:?} instead of {want:?}");
    }

    const HD: YuvColors = YuvColors {
        matrix: Matrix::Bt709,
        full_range: false,
        left_sited: true,
    };
    const SD: YuvColors = YuvColors {
        matrix: Matrix::Bt601,
        ..HD
    };

    #[test]
    fn black_white_and_grey_have_no_colour() {
        for colors in [HD, SD] {
            near(rgb(colors, [16, 128, 128]), [0.0; 3]);
            near(rgb(colors, [235, 128, 128]), [255.0; 3]);
            near(rgb(colors, [126, 128, 128]), [128.1; 3]);
        }
        let full = YuvColors {
            full_range: true,
            ..HD
        };
        near(rgb(full, [0, 128, 128]), [0.0; 3]);
        near(rgb(full, [255, 128, 128]), [255.0; 3]);
        near(rgb(full, [128, 128, 128]), [128.0; 3]);
    }

    #[test]
    fn the_primaries_of_each_standard_come_back() {
        // Values of the standards' own colour bars (100 %), 8 bits.
        near(rgb(HD, [63, 102, 240]), [255.0, 0.0, 0.0]);
        near(rgb(HD, [173, 42, 26]), [0.0, 255.0, 0.0]);
        near(rgb(HD, [32, 240, 118]), [0.0, 0.0, 255.0]);
        near(rgb(SD, [81, 90, 240]), [254.0, 0.0, 0.0]);
        near(rgb(SD, [145, 54, 34]), [0.0, 255.0, 1.0]);
        near(rgb(SD, [41, 240, 110]), [0.0, 0.0, 255.0]);
        let uhd = YuvColors {
            matrix: Matrix::Bt2020,
            ..HD
        };
        near(rgb(uhd, [74, 97, 240]), [255.0, 0.0, 0.3]);
    }

    #[test]
    fn ffmpeg_s_names_are_known() {
        assert_eq!(Matrix::named("bt709"), Some(Matrix::Bt709));
        assert_eq!(Matrix::named("smpte170m"), Some(Matrix::Bt601));
        assert_eq!(Matrix::named("bt470bg"), Some(Matrix::Bt601));
        assert_eq!(Matrix::named("bt2020nc"), Some(Matrix::Bt2020));
        assert_eq!(Matrix::named("progressive"), None);
        assert_eq!(Matrix::default(), Matrix::Bt601, "what ffmpeg takes too");
    }
}
