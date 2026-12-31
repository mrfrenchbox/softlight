//! ILDA files (`.ild`): ready-made laser pictures and animations, the
//! format every laser program writes. Formats 0, 1, 4 and 5 (pictures, in
//! space or flat, with a palette or their own colours) and 2 (a palette).
//! The file comes from anywhere: whatever it holds, it is read or refused,
//! never more.

use std::fmt;

use crate::path::{Color, Path, Vertex, XY};

/// Most points read from a file: a long animation, not a trap.
const MOST_POINTS: usize = 4_000_000;
/// The bytes before each picture.
const HEADER: usize = 32;

/// Why a file is no ILDA file softlight can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IldError {
    /// It does not begin as one.
    NotIlda,
    /// A format number the standard does not have.
    Format(u8),
    /// It has no picture.
    Empty,
    /// More than `MOST_POINTS`.
    TooLong,
}

impl fmt::Display for IldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotIlda => write!(f, "ce n'est pas un fichier ILDA"),
            Self::Format(n) => write!(f, "fichier ILDA d'un format inconnu ({n})"),
            Self::Empty => write!(f, "fichier ILDA sans image"),
            Self::TooLong => write!(f, "fichier ILDA trop long"),
        }
    }
}

impl std::error::Error for IldError {}

/// The pictures of a file, each as lines in a drawing's square (0..1, y
/// down). A file cut short gives the pictures it has whole.
pub fn read(bytes: &[u8]) -> Result<Vec<Vec<Path>>, IldError> {
    let mut palette = default_palette();
    let (mut frames, mut points, mut rest) = (Vec::new(), 0, bytes);
    if !rest.starts_with(b"ILDA") {
        return Err(IldError::NotIlda);
    }
    while let Some(header) = rest.get(..HEADER).filter(|h| h.starts_with(b"ILDA")) {
        let format = header[7];
        let size = match format {
            0 | 5 => 8,
            1 => 6,
            2 => 3,
            4 => 10,
            other => return Err(IldError::Format(other)),
        };
        let count = usize::from(u16::from_be_bytes([header[24], header[25]]));
        // An empty picture ends the file.
        let Some(records) = rest.get(HEADER..HEADER + count * size).filter(|_| count > 0) else { break };
        rest = &rest[HEADER + count * size..];
        points += count;
        if points > MOST_POINTS {
            return Err(IldError::TooLong);
        }
        if format == 2 {
            palette = records.as_chunks().0.iter().map(|[r, g, b]| rgb(*r, *g, *b)).collect();
        } else {
            frames.push(picture(records.chunks_exact(size), format, &palette));
        }
    }
    if frames.is_empty() { Err(IldError::Empty) } else { Ok(frames) }
}

/// One picture: a new line each time the beam comes back on.
fn picture<'a>(records: impl Iterator<Item = &'a [u8]>, format: u8, palette: &[Color]) -> Vec<Path> {
    /// The bit of a point that says the beam is off on the way to it.
    const BLANKED: u8 = 0x40;
    let mut paths: Vec<Path> = Vec::new();
    let (mut run, mut from): (Vec<Vertex>, Option<XY>) = (Vec::new(), None);
    for r in records {
        // In space (0 and 4), the depth is left out: seen from the front.
        let flat = if matches!(format, 0 | 4) { 6 } else { 4 };
        let axis = |high: u8, low: u8| f32::from(i16::from_be_bytes([high, low])) / 65535.0;
        let at = [axis(r[0], r[1]) + 0.5, 0.5 - axis(r[2], r[3])];
        let color = if format >= 4 { rgb(r[flat + 3], r[flat + 2], r[flat + 1]) } else { palette.get(usize::from(r[flat + 1])).copied().unwrap_or([1.0; 3]) };
        if r[flat] & BLANKED == 0 {
            if run.is_empty() {
                run.push(Vertex { at: from.unwrap_or(at), color });
            }
            run.push(Vertex { at, color });
        } else if !run.is_empty() {
            paths.push(Path { vertices: std::mem::take(&mut run), closed: false });
        }
        from = Some(at);
    }
    if !run.is_empty() {
        paths.push(Path { vertices: run, closed: false });
    }
    paths
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    [r, g, b].map(|c| f32::from(c) / 255.0)
}

/// The palette of the standard, for files that bring none: from red round
/// to magenta, then to white and back towards red.
fn default_palette() -> Vec<Color> {
    const STOPS: [(u8, Color); 8] = [
        (0, [1.0, 0.0, 0.0]),
        (16, [1.0, 1.0, 0.0]),
        (24, [0.0, 1.0, 0.0]),
        (31, [0.0, 1.0, 1.0]),
        (40, [0.0, 0.0, 1.0]),
        (48, [1.0, 0.0, 1.0]),
        (56, [1.0, 1.0, 1.0]),
        (64, [1.0, 0.0, 0.0]),
    ];
    let mut palette = Vec::with_capacity(64);
    for pair in STOPS.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        for i in from..to {
            let t = f32::from(i - from) / f32::from(to - from);
            palette.push([0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t));
        }
    }
    palette
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(format: u8, records: &[&[u8]]) -> Vec<u8> {
        let mut out = b"ILDA\0\0\0".to_vec();
        out.push(format);
        out.extend([0; 16]);
        out.extend(u16::try_from(records.len()).unwrap().to_be_bytes());
        out.extend([0; 6]);
        assert_eq!(out.len(), HEADER);
        out.extend(records.concat());
        out
    }

    /// A flat point with its own colour.
    fn point(x: i16, y: i16, blanked: bool, color: [u8; 3]) -> Vec<u8> {
        let mut out = [x.to_be_bytes(), y.to_be_bytes()].concat();
        out.extend([if blanked { 0x40 } else { 0 }, color[2], color[1], color[0]]);
        out
    }

    #[test]
    fn a_flat_picture_with_its_colours_gives_its_lines() {
        let records = [point(-32767, 32767, true, [0; 3]), point(32767, 32767, false, [255, 0, 0]), point(0, 0, true, [0; 3]), point(0, -32767, false, [0, 0, 255])];
        let file = [section(5, &records.iter().map(Vec::as_slice).collect::<Vec<_>>()), section(5, &[])].concat();
        let frames = read(&file).unwrap();
        assert_eq!((frames.len(), frames[0].len()), (1, 2));
        let line = &frames[0][0];
        assert_eq!(line.vertices[1].color, [1.0, 0.0, 0.0]);
        let near = |a: XY, b: XY| (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
        assert!(near(line.vertices[0].at, [0.0, 0.0]) && near(line.vertices[1].at, [1.0, 0.0]), "top left to top right: {line:?}");
        assert!(near(frames[0][1].vertices[1].at, [0.5, 1.0]));
    }

    #[test]
    fn the_palette_is_the_files_own_or_the_standard_one() {
        // In space, colour by number: x, y, z, state, number.
        let green = [0, 0, 0, 0, 0, 0, 0, 24];
        assert_eq!(read(&section(0, &[&green])).unwrap()[0][0].vertices[0].color, [0.0, 1.0, 0.0]);
        let own = [section(2, &[&[255, 255, 255], &[0, 0, 255]]), section(1, &[&[0, 0, 0, 0, 0, 1]])].concat();
        assert_eq!(read(&own).unwrap()[0][0].vertices[0].color, [0.0, 0.0, 1.0]);
        let standard = default_palette();
        assert_eq!((standard.len(), standard[56]), (64, [1.0; 3]));
    }

    #[test]
    fn a_bad_file_is_refused_and_a_cut_one_keeps_what_it_has() {
        assert_eq!(read(b""), Err(IldError::NotIlda));
        assert_eq!(read(b"RIFF...."), Err(IldError::NotIlda));
        assert_eq!(read(&section(3, &[])), Err(IldError::Format(3)));
        assert_eq!(read(&section(5, &[])), Err(IldError::Empty));
        let whole = section(5, &[&point(0, 0, false, [255; 3])]);
        for cut in 0..whole.len() {
            assert!(read(&whole[..cut]).is_err());
        }
        let two = [whole.clone(), whole[..36].to_vec()].concat();
        assert_eq!(read(&two).unwrap().len(), 1);
    }
}
