//! What a phone sends, read and checked: short JSON texts, one per gesture
//! (`{"t":"scene","r":3,"i":2}`). Anything unknown, out of bounds or not a
//! number is refused here, so nobody after has to doubt an `Order`.
//!
//! Pure functions, called by each phone's thread (`server`).

use serde::Deserialize;

/// Longest text accepted from a phone, in bytes.
pub const MAX_TEXT: usize = 2048;
/// Longest name a phone may give itself, in characters.
pub const MAX_NAME: usize = 40;

/// Which fixtures an order is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Every fixture.
    All,
    /// A group of the show, by its place in the lists last published.
    Group(usize),
}

/// What a paired phone asks. Places (`usize`) are those of the lists last
/// published; `lists` is the number they were published with, so an order
/// about lists that changed since can be told apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// The next scene.
    Go,
    /// The scene before.
    Previous,
    /// Launch a scene.
    Scene { lists: u32, index: usize },
    /// A finger went down on a cue, or up.
    Cue { lists: u32, index: usize, down: bool },
    /// The grand master, 0 to 1.
    Master(f32),
    /// A tap of the tempo.
    Tap,
    /// Scenes follow each other by themselves, or not.
    Auto(bool),
    /// Everything black, or not.
    Blackout(bool),
    /// The lasers' switch cut. There is no order to turn it on: only the
    /// operator does, on softlight's screen, after its question.
    LaserCut,
    /// Intensity, 0 to 1.
    Intensity { lists: u32, target: Target, level: f32 },
    /// A colour (red, green, blue).
    Color { lists: u32, target: Target, rgb: [u8; 3] },
    /// A palette of the show.
    Palette { lists: u32, target: Target, index: usize },
    /// Moving heads turned by a part of their travel (−1 to 1).
    Turn { lists: u32, target: Target, delta: [f32; 2] },
    /// Back to what the scene says.
    Release { lists: u32, target: Target },
}

impl Order {
    /// A finger lifted: never dropped, whatever the phone sends besides,
    /// or what it held would stay.
    #[must_use]
    pub const fn lets_go(&self) -> bool {
        matches!(self, Self::Cue { down: false, .. })
    }
}

/// A text from a phone, once read.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// It was paired before.
    Hello(String),
    /// It wants to be paired: the code typed, its name.
    Pair { code: String, name: String },
    /// It is still there.
    Alive,
    /// It asks something of the show.
    Order(Order),
}

/// The texts as they are written; `r`: the lists' number, `i`: a place,
/// `g`: a group (absent: every fixture).
#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Text {
    Hello { token: String },
    Pair { code: String, name: String },
    Ping,
    Go,
    Previous,
    Scene { r: u32, i: usize },
    Cue { r: u32, i: usize, down: bool },
    Master { v: f32 },
    Tap,
    Auto { on: bool },
    Blackout { on: bool },
    Lasercut,
    Dim { r: u32, g: Option<usize>, v: f32 },
    Color { r: u32, g: Option<usize>, c: [u8; 3] },
    Palette { r: u32, g: Option<usize>, i: usize },
    Turn { r: u32, g: Option<usize>, x: f32, y: f32 },
    Release { r: u32, g: Option<usize> },
}

/// Reads a phone's text; `None` when it means nothing.
pub fn read(text: &str) -> Option<Said> {
    if text.len() > MAX_TEXT {
        return None;
    }
    let target = |g: Option<usize>| g.map_or(Target::All, Target::Group);
    let order = match serde_json::from_str::<Text>(text).ok()? {
        Text::Hello { token } => return Some(Said::Hello(token)),
        Text::Pair { code, name } => return Some(Said::Pair { code, name: tidy_name(&name) }),
        Text::Ping => return Some(Said::Alive),
        Text::Go => Order::Go,
        Text::Previous => Order::Previous,
        Text::Scene { r, i } => Order::Scene { lists: r, index: i },
        Text::Cue { r, i, down } => Order::Cue { lists: r, index: i, down },
        Text::Master { v } => Order::Master(within(v, 0.0)?),
        Text::Tap => Order::Tap,
        Text::Auto { on } => Order::Auto(on),
        Text::Blackout { on } => Order::Blackout(on),
        Text::Lasercut => Order::LaserCut,
        Text::Dim { r, g, v } => Order::Intensity { lists: r, target: target(g), level: within(v, 0.0)? },
        Text::Color { r, g, c } => Order::Color { lists: r, target: target(g), rgb: c },
        Text::Palette { r, g, i } => Order::Palette { lists: r, target: target(g), index: i },
        Text::Turn { r, g, x, y } => Order::Turn { lists: r, target: target(g), delta: [within(x, -1.0)?, within(y, -1.0)?] },
        Text::Release { r, g } => Order::Release { lists: r, target: target(g) },
    };
    Some(Said::Order(order))
}

/// A number brought between `low` and 1; `None` when it is not one.
fn within(value: f32, low: f32) -> Option<f32> {
    value.is_finite().then(|| value.clamp(low, 1.0))
}

/// A phone's name on one short line, never empty.
pub fn tidy_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME).collect();
    let clean = clean.trim();
    if clean.is_empty() { "Téléphone".to_owned() } else { clean.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gesture_is_read() {
        let order = |text: &str| match read(text) {
            Some(Said::Order(order)) => order,
            other => panic!("{text}: {other:?}"),
        };
        assert_eq!(order(r#"{"t":"go"}"#), Order::Go);
        assert_eq!(order(r#"{"t":"previous"}"#), Order::Previous);
        assert_eq!(order(r#"{"t":"scene","r":3,"i":2}"#), Order::Scene { lists: 3, index: 2 });
        assert_eq!(order(r#"{"t":"cue","r":3,"i":1,"down":false}"#), Order::Cue { lists: 3, index: 1, down: false });
        assert_eq!(order(r#"{"t":"dim","r":1,"g":4,"v":0.5}"#), Order::Intensity { lists: 1, target: Target::Group(4), level: 0.5 });
        assert_eq!(order(r#"{"t":"color","r":1,"c":[255,0,10]}"#), Order::Color { lists: 1, target: Target::All, rgb: [255, 0, 10] });
        assert_eq!(order(r#"{"t":"turn","r":1,"g":0,"x":-0.1,"y":0.2}"#), Order::Turn { lists: 1, target: Target::Group(0), delta: [-0.1, 0.2] });
        assert_eq!(order(r#"{"t":"blackout","on":true}"#), Order::Blackout(true));
        assert_eq!(order(r#"{"t":"lasercut"}"#), Order::LaserCut);
        assert_eq!(read(r#"{"t":"ping"}"#), Some(Said::Alive));
    }

    #[test]
    fn numbers_stay_within_bounds() {
        assert_eq!(read(r#"{"t":"master","v":7}"#), Some(Said::Order(Order::Master(1.0))));
        assert_eq!(read(r#"{"t":"master","v":-3}"#), Some(Said::Order(Order::Master(0.0))));
        assert_eq!(read(r#"{"t":"turn","r":0,"x":-9,"y":9}"#), Some(Said::Order(Order::Turn { lists: 0, target: Target::All, delta: [-1.0, 1.0] })));
        assert_eq!(read(r#"{"t":"master","v":1e999}"#), None, "infinite");
    }

    #[test]
    fn nonsense_is_refused_without_a_word() {
        for text in ["", "go", "{}", "[]", r#"{"t":"efface tout"}"#, r#"{"t":"scene","r":1,"i":-2}"#, r#"{"t":"color","r":1,"c":[1,2]}"#, r#"{"t":"color","r":1,"c":[1,2,300]}"#, r#"{"t":"master","v":"fort"}"#] {
            assert_eq!(read(text), None, "{text}");
        }
        let long = format!(r#"{{"t":"hello","token":"{}"}}"#, "a".repeat(MAX_TEXT));
        assert_eq!(read(&long), None, "too long");
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(tidy_name("  Mon\ntéléphone\u{7} "), "Montéléphone");
        assert_eq!(tidy_name(" \t"), "Téléphone");
        assert_eq!(tidy_name(&"x".repeat(200)).chars().count(), MAX_NAME);
    }
}
