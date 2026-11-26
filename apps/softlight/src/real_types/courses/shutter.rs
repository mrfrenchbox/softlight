//! A shutter channel's parts: where it is closed, where it is open, its
//! strobe (in flashes per second when the file says) and its other modes
//! (pulse, random…). Found once per type from the names of its functions
//! and named ranges (`Shutter::of`, when the mirror of the patch is
//! rebuilt); asked per frame by ranges only.

use sl_show::functions::{Function, Range};

use super::{Course, raw, unit};

/// What a shutter channel offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shutter {
    /// The values that close it.
    pub closed: Option<Range>,
    /// The values that open it.
    pub open: Option<Range>,
    /// The strobe function, by its place.
    pub strobe: Option<usize>,
    /// Its other functions, by their places.
    pub others: Vec<usize>,
}

/// The state a shutter's value puts it in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShutterState {
    /// Closed: no light.
    Closed,
    /// Open.
    Open,
    /// Strobing, at this many flashes per second when the file says.
    Strobe(Option<f32>),
    /// One of its other modes, by the function's place.
    Other(usize),
}

/// Whether a name says « open » (in the languages GDTF files use).
fn says_open(name: &str) -> bool {
    let name = name.to_lowercase();
    (name.contains("open") || name.contains("ouvert")) && !name.contains("close") && !name.contains("fermé")
}

/// Whether a name says « closed ».
fn says_closed(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("close") || name.contains("fermé") || name.contains("ferme")
}

/// Whether a shutter function strobes (its GDTF attribute, else its name).
fn strobes(function: &Function) -> bool {
    function.attribute.contains("Strobe") || function.name.to_lowercase().contains("strob")
}

impl Shutter {
    /// The parts of a shutter course; `None` when it shows neither a strobe
    /// nor an open or closed position.
    #[must_use]
    pub fn of(course: &Course) -> Option<Self> {
        let functions = course.functions.all();
        let strobe = functions.iter().position(strobes);
        let named = |says: fn(&str) -> bool| {
            let set = functions.iter().filter(|f| !strobes(f)).flat_map(|f| &f.sets).find(|s| says(&s.name)).map(|s| s.range);
            set.or_else(|| functions.iter().find(|f| !strobes(f) && f.sets.is_empty() && says(&f.name)).map(|f| f.range))
        };
        let (open, closed) = (named(says_open), named(says_closed));
        let others = (0..functions.len())
            .filter(|i| Some(*i) != strobe)
            .filter(|i| functions.get(*i).is_some_and(|f| !says_open(&f.name) && !says_closed(&f.name) && !f.sets.iter().any(|s| says_open(&s.name) || says_closed(&s.name))))
            .collect();
        (strobe.is_some() || open.is_some() || closed.is_some()).then_some(Self { closed, open, strobe, others })
    }

    /// The value that closes it (0..1).
    #[must_use]
    pub fn closed_value(&self) -> Option<f32> {
        self.closed.map(|r| unit(r.middle()))
    }

    /// The value that opens it (0..1).
    #[must_use]
    pub fn open_value(&self) -> Option<f32> {
        self.open.map(|r| unit(r.middle()))
    }

    /// The state `value` puts the shutter in.
    #[must_use]
    pub fn state(&self, course: &Course, value: f32) -> ShutterState {
        let raw = raw(value);
        match course.functions.at(raw) {
            Some((i, f)) if Some(i) == self.strobe => ShutterState::Strobe(f.physical_at(raw)),
            Some((i, _)) if self.others.contains(&i) => ShutterState::Other(i),
            _ if self.closed.is_some_and(|r| r.contains(raw)) => ShutterState::Closed,
            _ => ShutterState::Open,
        }
    }

    /// The value strobing at `hz` flashes per second, brought to what the
    /// fixture can do; the function's middle when the file gives no speed.
    #[must_use]
    pub fn strobe_value(&self, course: &Course, hz: f32) -> Option<f32> {
        let function = course.functions.all().get(self.strobe?)?;
        Some(unit(function.raw_for(hz).unwrap_or_else(|| function.range.middle())))
    }

    /// The slowest and fastest flashes per second its strobe gives.
    #[must_use]
    pub fn strobe_span(&self, course: &Course) -> Option<(f32, f32)> {
        let span = course.functions.all().get(self.strobe?)?.physical.filter(|s| !s.flat())?;
        Some((span.from.min(span.to), span.from.max(span.to)))
    }
}
