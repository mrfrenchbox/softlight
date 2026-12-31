//! What every way of sharing pictures gives: a source of softlight
//! (`Outlet`) and a source being read (`Inlet`), each made and used by one
//! thread (`broadcast`, `reader`), and the pictures that go through them.
//! What a picture says of itself is checked here (`layout`) before a byte
//! of it is read.

use std::time::Duration;

/// Side of the largest picture taken, in pixels.
pub const MAX_SIDE: u32 = 8192;

/// The order of a pixel's four bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Rgbx,
    Bgrx,
}

/// A picture to send: whole lines from the top, four bytes a pixel, the
/// fourth one without meaning.
#[derive(Debug)]
pub struct Sent<'a> {
    pub size: (u32, u32),
    /// Bytes from one line to the next.
    pub stride: u32,
    pub order: Order,
    pub data: &'a [u8],
}

impl Sent<'_> {
    /// Whether every line it speaks of is there, whole.
    pub fn is_whole(&self) -> bool {
        layout(self.size, self.stride as usize).is_ok_and(|_| self.data.len() >= self.stride as usize * self.size.1 as usize)
    }

    /// Its lines, from the top, without what is between them.
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))] // tested on every system
    pub fn lines(&self) -> impl DoubleEndedIterator<Item = &[u8]> {
        let line = self.size.0 as usize * 4;
        self.data.chunks_exact(self.stride.max(4) as usize).take(self.size.1 as usize).filter_map(move |row| row.get(..line))
    }
}

/// A picture just received, four bytes a pixel.
#[derive(Debug)]
pub struct Received<'a> {
    pub size: (u32, u32),
    /// Bytes from one line to the next.
    pub stride: usize,
    pub order: Order,
    pub data: &'a [u8],
    /// The fourth byte means nothing.
    pub opaque: bool,
    /// The first line is the lowest one.
    pub from_below: bool,
}

impl Received<'_> {
    /// Copies it into `to`, lines from the top, one against the other, red
    /// first; whether every pixel is opaque.
    ///
    /// A picture whose every pixel says it cannot be seen comes from a
    /// program that does not care for transparency: it is taken as opaque.
    pub fn copy(&self, to: &mut Vec<u8>) -> bool {
        to.clear();
        let line = self.size.0 as usize * 4;
        let mut add = |row: &[u8]| {
            let row = &row[..line.min(row.len())];
            match self.order {
                Order::Rgbx => to.extend_from_slice(row),
                Order::Bgrx => to.extend(row.as_chunks::<4>().0.iter().flat_map(|&[b, g, r, a]| [r, g, b, a])),
            }
        };
        let rows = self.data.chunks(self.stride.max(4)).take(self.size.1 as usize);
        if self.from_below {
            rows.rev().for_each(&mut add);
        } else {
            rows.for_each(&mut add);
        }
        self.opaque || to.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0)
    }
}

/// What came during a wait.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Nothing,
    Picture,
    /// A picture that cannot be shown: why, in French.
    Refused(String),
    /// The connection broke: another `Inlet` is needed.
    Broken,
}

/// Softlight as a source, until it is dropped.
pub trait Outlet {
    /// Its whole name, as other programs show it.
    fn full_name(&self) -> String;
    /// How many programs read it now; `None`: this way does not tell.
    fn watchers(&self) -> Option<usize>;
    /// Sends a picture; back once its bytes are no longer needed. `false`:
    /// it was not sent.
    fn send(&mut self, picture: &Sent<'_>) -> bool;
}

/// One source being read, found by its name and found again when it comes
/// back.
pub trait Inlet {
    /// Waits for a picture, `time` at most, and gives it to `take`.
    fn next(&mut self, time: Duration, take: &mut dyn FnMut(&Received<'_>)) -> Heard;
    /// Whether the source is there.
    fn connected(&self) -> bool;
}

/// Checks the size of a picture of four bytes a pixel and its lines (0: one
/// against the other): the bytes of a line, and those of the whole up to
/// its last pixel; refused, in French, when it makes no sense.
pub fn layout((width, height): (u32, u32), stride: usize) -> Result<(usize, usize), String> {
    let line = width as usize * 4;
    let stride = if stride == 0 { line } else { stride };
    let fine = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height) && (line..=MAX_SIDE as usize * 16).contains(&stride);
    if !fine {
        return Err(format!("l'image reçue a une taille que softlight ne prend pas ({width} × {height})"));
    }
    Ok((stride, stride * (height as usize - 1) + line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_whose_size_makes_no_sense_is_refused_before_it_is_read() {
        assert_eq!(layout((4, 2), 0), Ok((16, 32)));
        assert_eq!(layout((4, 2), 20), Ok((20, 36)), "padded lines: the last one stops at its last pixel");
        for (size, stride) in [((0, 2), 0), ((4, 0), 0), ((4, 2), 15), ((100_000, 2), 0), ((4, 2), usize::MAX)] {
            assert!(layout(size, stride).is_err(), "{size:?} {stride}");
        }
    }

    #[test]
    fn a_picture_to_send_needs_all_its_lines() {
        let sent = |data: &'static [u8], stride| Sent { size: (1, 2), stride, order: Order::Rgbx, data };
        assert!(sent(&[1, 2, 3, 4, 9, 9, 9, 9, 5, 6, 7, 8, 9, 9, 9, 9], 8).is_whole());
        assert!(!sent(&[0; 15], 8).is_whole() && !sent(&[0; 16], 2).is_whole());
        let lines: Vec<_> = sent(&[1, 2, 3, 4, 9, 9, 9, 9, 5, 6, 7, 8, 9, 9, 9, 9], 8).lines().map(<[u8]>::to_vec).collect();
        assert_eq!(lines, [[1, 2, 3, 4], [5, 6, 7, 8]], "without the padding");
    }

    #[test]
    fn a_picture_received_is_put_red_first_and_the_right_way_up() {
        // Two lines of one pixel, padded; the last one is cut at its pixel.
        let data = [1, 2, 3, 255, 77, 77, 77, 77, 4, 5, 6, 128];
        let received = |order, from_below| Received { size: (1, 2), stride: 8, order, data: &data, opaque: false, from_below };
        let mut to = vec![42];
        assert!(!received(Order::Rgbx, false).copy(&mut to));
        assert_eq!(to, [1, 2, 3, 255, 4, 5, 6, 128]);
        received(Order::Bgrx, false).copy(&mut to);
        assert_eq!(to, [3, 2, 1, 255, 6, 5, 4, 128]);
        received(Order::Rgbx, true).copy(&mut to);
        assert_eq!(to, [4, 5, 6, 128, 1, 2, 3, 255]);
    }

    #[test]
    fn a_source_that_forgets_its_transparency_is_seen() {
        let copy = |data: &[u8]| Received { size: (2, 1), stride: 8, order: Order::Rgbx, data, opaque: false, from_below: false }.copy(&mut Vec::new());
        assert!(copy(&[9, 9, 9, 0, 9, 9, 9, 0]), "nothing would be seen otherwise");
        assert!(!copy(&[9, 9, 9, 0, 9, 9, 9, 1]));
    }
}
