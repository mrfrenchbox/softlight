//! Texts, as lines a beam can follow: a font of straight strokes made for
//! softlight, capitals only (small letters are drawn as capitals), with
//! the accents of French.

use crate::path::XY;

/// A letter's grid: 4 wide, 6 high, y down.
const HIGH: f32 = 6.0;
/// Between two letters, in grid steps.
const GAP: f32 = 1.5;
/// A space's width.
const SPACE: f32 = 3.0;

/// The strokes of a character: each a run of places on the grid (« 04 » is
/// x 0, y 4), two strokes parted by « ; ». `None`: not in the font.
const fn strokes(c: char) -> Option<&'static str> {
    Some(match c {
        'A' => "06 02 20 42 46;04 44",
        'B' => "00 06 36 45 44 33 42 41 30 00;03 33",
        'C' => "41 30 10 01 05 16 36 45",
        'D' => "00 06 26 44 42 20 00",
        'E' => "40 00 06 46;03 33",
        'F' => "40 00 06;03 33",
        'G' => "41 30 10 01 05 16 36 45 43 23",
        'H' => "00 06;03 43;40 46",
        'I' => "00 06",
        'J' => "30 35 26 16 05",
        'K' => "00 06;40 03 46",
        'L' => "00 06 46",
        'M' => "06 00 23 40 46",
        'N' => "06 00 46 40",
        'O' => "10 30 41 45 36 16 05 01 10",
        'P' => "06 00 30 41 42 33 03",
        'Q' => "10 30 41 45 36 16 05 01 10;24 46",
        'R' => "06 00 30 41 42 33 03;23 46",
        'S' => "41 30 10 01 02 13 33 44 45 36 16 05",
        'T' => "00 40;20 26",
        'U' => "00 05 16 36 45 40",
        'V' => "00 26 40",
        'W' => "00 16 23 36 40",
        'X' => "00 46;40 06",
        'Y' => "00 23 40;23 26",
        'Z' => "00 40 06 46",
        '0' => "10 30 41 45 36 16 05 01 10;14 32",
        '1' => "01 10 16",
        '2' => "01 10 30 41 42 06 46",
        '3' => "01 10 30 41 42 33 44 45 36 16 05;13 33",
        '4' => "36 30 04 44",
        '5' => "40 00 03 33 44 45 36 06",
        '6' => "30 10 01 05 16 36 45 44 33 03",
        '7' => "00 40 16",
        '8' => "13 02 01 10 30 41 42 33 13 04 05 16 36 45 44 33",
        '9' => "43 13 02 01 10 30 41 45 36 16",
        '.' => "05 06",
        ',' => "15 06",
        ':' => "01 02;04 05",
        '!' => "00 04;05 06",
        '?' => "01 10 30 41 42 23 24;25 26",
        '-' => "03 33",
        '+' => "03 43;21 25",
        '=' => "02 42;04 44",
        '/' => "06 40",
        '\'' | '’' => "00 01",
        '"' => "00 01;20 21",
        '(' => "10 01 05 16",
        ')' => "00 11 15 06",
        '&' => "46 02 01 10 20 31 32 04 05 16 26 44",
        '<' => "40 03 46",
        '>' => "00 43 06",
        '♥' => "26 03 01 10 21 30 41 43 26",
        _ => return None,
    })
}

/// A letter without its accent, and the accent's stroke above it (or the
/// cedilla below), on the letter's grid.
const fn accent(c: char) -> Option<(char, &'static [XY])> {
    const ACUTE: &[XY] = &[[1.5, -0.6], [2.6, -1.8]];
    const GRAVE: &[XY] = &[[2.5, -0.6], [1.4, -1.8]];
    const HAT: &[XY] = &[[1.0, -0.6], [2.0, -1.8], [3.0, -0.6]];
    const DOTS: &[XY] = &[[1.0, -1.2], [3.0, -1.2]];
    const CEDILLA: &[XY] = &[[2.0, 6.0], [2.6, 7.0], [1.6, 7.4]];
    Some(match c {
        'É' => ('E', ACUTE),
        'È' => ('E', GRAVE),
        'À' => ('A', GRAVE),
        'Ù' => ('U', GRAVE),
        'Ê' => ('E', HAT),
        'Â' => ('A', HAT),
        'Î' => ('I', HAT),
        'Ô' => ('O', HAT),
        'Û' => ('U', HAT),
        'Ë' => ('E', DOTS),
        'Ï' => ('I', DOTS),
        'Ö' => ('O', DOTS),
        'Ü' => ('U', DOTS),
        'Ç' => ('C', CEDILLA),
        _ => return None,
    })
}

/// A text as open strokes, in a square of a drawing (0..1, y down): on one
/// line per line of the text, each centred, as large as fits. What the
/// font does not have is left out (`unknown`).
#[must_use]
pub fn lines(text: &str) -> Vec<Vec<XY>> {
    /// Between two lines, in grid steps: room for an accent.
    const LEADING: f32 = 3.5;
    let rows: Vec<(Vec<Vec<XY>>, f32)> = text.lines().map(row).collect();
    let widest = rows.iter().map(|(_, wide)| *wide).fold(0.0, f32::max);
    if widest <= 0.0 {
        return Vec::new();
    }
    #[allow(clippy::cast_precision_loss)] // a few lines
    let high = rows.len() as f32 * (HIGH + LEADING) - LEADING;
    let scale = 1.0 / widest.max(high);
    let mut out = Vec::new();
    let mut top = 0.5 - high * scale / 2.0;
    for (strokes, wide) in rows {
        let left = 0.5 - wide * scale / 2.0;
        out.extend(strokes.into_iter().map(|s| s.into_iter().map(|p| [left + p[0] * scale, top + p[1] * scale]).collect::<Vec<XY>>()));
        top += (HIGH + LEADING) * scale;
    }
    out
}

/// The characters of `text` the font does not have, once each.
#[must_use]
pub fn unknown(text: &str) -> Vec<char> {
    let mut missing: Vec<char> = text.chars().filter(|c| !c.is_whitespace() && upper(*c).all(|c| strokes(accent(c).map_or(c, |a| a.0)).is_none())).collect();
    missing.sort_unstable();
    missing.dedup();
    missing
}

fn upper(c: char) -> impl Iterator<Item = char> {
    c.to_uppercase()
}

/// One line of text on the grid, and its width.
fn row(text: &str) -> (Vec<Vec<XY>>, f32) {
    let (mut out, mut x) = (Vec::new(), 0.0);
    for c in text.chars().flat_map(upper) {
        let (letter, mark) = accent(c).map_or((c, None), |(letter, mark)| (letter, Some(mark)));
        let Some(drawn) = strokes(letter) else {
            x += if c.is_whitespace() { SPACE } else { 0.0 };
            continue;
        };
        let letter: Vec<Vec<XY>> = drawn.split(';').map(|stroke| stroke.split(' ').filter_map(place).collect()).collect();
        let wide = letter.iter().flatten().map(|p| p[0]).fold(0.0, f32::max);
        // The accents are drawn for a wide letter: brought over a narrow one.
        let over = wide / 2.0 - 2.0;
        out.extend(letter.into_iter().map(|s| s.into_iter().map(|p| [p[0] + x, p[1]]).collect()));
        out.extend(mark.map(|m| m.iter().map(|p| [p[0] + x + over, p[1]]).collect()));
        x += wide + GAP;
    }
    (out, (x - GAP).max(0.0))
}

/// « 04 » on the grid.
fn place(digits: &str) -> Option<XY> {
    let mut digits = digits.chars().filter_map(|d| d.to_digit(10)).filter_map(|d| u8::try_from(d).ok()).map(f32::from);
    Some([digits.next()?, digits.next()?])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(lines: &[Vec<XY>]) -> (XY, XY) {
        lines.iter().flatten().fold(([f32::MAX; 2], [f32::MIN; 2]), |(low, high), p| ([low[0].min(p[0]), low[1].min(p[1])], [high[0].max(p[0]), high[1].max(p[1])]))
    }

    #[test]
    fn every_character_of_the_font_is_drawn_on_its_grid() {
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,:!?-+=/'\"()&<>♥".chars() {
            let (drawn, _) = row(&c.to_string());
            assert!(!drawn.is_empty() && drawn.iter().all(|s| s.len() > 1), "{c}");
            assert!(drawn.iter().flatten().all(|p| p[0] <= 4.0 && p[1] <= HIGH), "{c}");
        }
    }

    #[test]
    fn a_text_is_centred_and_fits_its_square() {
        let (low, high) = bounds(&lines("Été 2027"));
        assert!(low[0] >= -1e-4 && high[0] <= 1.0001 && (low[0] + high[0] - 1.0).abs() < 1e-3, "{low:?} {high:?}");
        let (low, high) = bounds(&lines("A\nB\nC\nD"));
        assert!(low[1] >= -1e-4 && high[1] <= 1.0001, "{low:?} {high:?}");
        assert!(lines("").is_empty() && lines(" \n ").is_empty());
    }

    #[test]
    fn small_letters_and_accents_are_drawn_and_the_rest_is_told() {
        assert_eq!(lines("été"), lines("ÉTÉ"));
        assert_eq!(lines("É").len(), lines("E").len() + 1);
        assert_eq!(unknown("Ça va ? 漢 @@"), ['@', '漢']);
        assert_eq!(unknown("Où êtes-vous, Noël !"), []);
    }
}
