//! A test rig of LED bars placed on the canvas, and how their pixels map
//! onto DMX universes.

use sl_dmx::DmxFrame;

/// Number of vertical LED bars across the canvas.
pub const BAR_COUNT: usize = 12;
/// RGB pixels per bar; 170 RGB pixels fill one universe (510 channels).
pub const PIXELS_PER_BAR: usize = 170;
/// Channels used by one RGB pixel.
const CHANNELS_PER_PIXEL: usize = 3;
/// Margin left free at each canvas edge, in canvas units (0..1).
const MARGIN: f32 = 0.05;

/// Canvas positions (0..1) of every LED pixel, bar after bar, top to bottom.
#[must_use]
pub fn led_positions() -> Vec<[f32; 2]> {
    let mut positions = Vec::with_capacity(BAR_COUNT * PIXELS_PER_BAR);
    for bar in 0..BAR_COUNT {
        let x = MARGIN + (1.0 - 2.0 * MARGIN) * fraction(bar, BAR_COUNT);
        for pixel in 0..PIXELS_PER_BAR {
            let y = MARGIN + (1.0 - 2.0 * MARGIN) * fraction(pixel, PIXELS_PER_BAR);
            positions.push([x, y]);
        }
    }
    positions
}

/// Builds one DMX universe per bar from sampled RGBA colours.
#[must_use]
pub fn universes_from_colors(colors: &[[u8; 4]]) -> Vec<DmxFrame> {
    colors
        .chunks(PIXELS_PER_BAR)
        .map(|bar| {
            let mut frame = DmxFrame::blackout();
            for (pixel, rgba) in bar.iter().enumerate() {
                for (offset, value) in rgba.iter().take(CHANNELS_PER_PIXEL).enumerate() {
                    let channel = pixel * CHANNELS_PER_PIXEL + offset + 1;
                    if let Ok(channel) = u16::try_from(channel) {
                        // Channels stay within 1..=510 for 170 pixels.
                        let _ = frame.set(channel, *value);
                    }
                }
            }
            frame
        })
        .collect()
}

/// Position of item `index` among `count`, from 0 to 1 inclusive.
fn fraction(index: usize, count: usize) -> f32 {
    let span = count.saturating_sub(1).max(1);
    #[allow(clippy::cast_precision_loss)] // indices are far below 2^24
    let value = index as f32 / span as f32;
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rig_has_one_position_per_pixel_inside_the_canvas() {
        let positions = led_positions();
        assert_eq!(positions.len(), BAR_COUNT * PIXELS_PER_BAR);
        assert!(
            positions
                .iter()
                .all(|[x, y]| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y))
        );
    }

    #[test]
    fn each_bar_fills_one_universe_in_rgb_order() {
        let mut colors = vec![[0u8; 4]; BAR_COUNT * PIXELS_PER_BAR];
        colors[0] = [10, 20, 30, 255];
        colors[PIXELS_PER_BAR - 1] = [1, 2, 3, 255];
        let universes = universes_from_colors(&colors);
        assert_eq!(universes.len(), BAR_COUNT);
        assert_eq!(universes[0].get(1), Ok(10));
        assert_eq!(universes[0].get(3), Ok(30));
        assert_eq!(universes[0].get(508), Ok(1));
        assert_eq!(universes[0].get(510), Ok(3));
        assert_eq!(universes[0].get(511), Ok(0));
    }
}
