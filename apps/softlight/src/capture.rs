//! A picture of the window for review without anyone at the screen. Set
//! `SOFTLIGHT_APERCU=out.png` (and optionally `SOFTLIGHT_APERCU_VUE=sorties`):
//! softlight builds a small test rig in an untitled show, saves the
//! window as PNG and closes, without saving anything. Without the
//! variable this module does nothing.

use std::path::PathBuf;

use sl_show::{Address, Attribute, Command, Fixture, FixtureId, Position, builtin};

use crate::session::Session;
use crate::ui::{Tab, UiState};

/// Seconds before the rig is built, to let the window settle.
const SCRIPT_AT: f64 = 1.0;
/// Seconds before the picture is taken.
const SHOT_AT: f64 = 3.0;

#[derive(Debug, Default)]
pub struct Capture {
    path: Option<PathBuf>,
    view: Option<String>,
    scripted: bool,
    requested: bool,
}

impl Capture {
    #[must_use]
    pub fn from_env() -> Self {
        Self { path: std::env::var_os("SOFTLIGHT_APERCU").map(PathBuf::from), view: std::env::var("SOFTLIGHT_APERCU_VUE").ok(), ..Self::default() }
    }

    #[must_use]
    pub const fn active(&self) -> bool {
        self.path.is_some()
    }

    /// Advances the scenario. Returns true when the window should close.
    pub fn update(&mut self, ctx: &egui::Context, session: &mut Session, state: &mut UiState) -> bool {
        if self.path.is_none() {
            return false;
        }
        let now = ctx.input(|i| i.time);
        if !self.scripted && now > SCRIPT_AT {
            self.scripted = true;
            build_rig(session, state, self.view.as_deref() == Some("sorties"));
        }
        if !self.requested && now > SHOT_AT {
            self.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        self.save_if_ready(ctx)
    }

    fn save_if_ready(&self, ctx: &egui::Context) -> bool {
        let Some(path) = &self.path else { return false };
        let image = ctx.input(|i| i.raw.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        let Some(image) = image else { return false };
        let [width, height] = image.size;
        let saved = u32::try_from(width).ok().zip(u32::try_from(height).ok()).and_then(|(w, h)| image::save_buffer(path, image.as_raw(), w, h, image::ExtendedColorType::Rgba8).ok());
        if saved.is_none() {
            eprintln!("aperçu non enregistré dans {}", path.display());
        }
        true
    }
}

/// Eight LED bars and two moving heads, some lit, three selected.
fn build_rig(session: &mut Session, state: &mut UiState, outputs: bool) {
    #[allow(clippy::cast_precision_loss)] // small counts
    let fixture = |id: u32, kind: usize, channel: u16, x: f32, y: f32| Fixture {
        id: FixtureId(id),
        name: if kind == builtin::MOVING_HEAD { format!("Lyre {}", id - 200) } else { format!("Barre {}", id - 100) },
        fixture_type: kind,
        mode: 0,
        address: Some(Address { universe: 1, channel }),
        position: Position { x, y },
    };
    let mut commands: Vec<Command> = Vec::new();
    for i in 0..8u16 {
        #[allow(clippy::cast_precision_loss)]
        let x = f32::from(i) - 3.5;
        commands.push(Command::AddFixture(fixture(101 + u32::from(i), builtin::RGB, 1 + i * 3, x, 0.0)));
    }
    commands.push(Command::AddFixture(fixture(201, builtin::MOVING_HEAD, 101, -2.0, 2.5)));
    commands.push(Command::AddFixture(fixture(202, builtin::MOVING_HEAD, 112, 2.0, 2.5)));
    for (id, attribute, value) in [(101, Attribute::Red, 1.0), (102, Attribute::Green, 0.8), (103, Attribute::Blue, 1.0), (104, Attribute::Red, 1.0), (104, Attribute::Blue, 0.6), (201, Attribute::Dimmer, 0.7), (201, Attribute::Pan, 0.3)] {
        commands.push(Command::SetValue { fixture: FixtureId(id), attribute, value: Some(value) });
    }
    if let Err(e) = session.show.apply(Command::Batch(commands)) {
        eprintln!("aperçu : {e}");
    }
    state.selection = vec![FixtureId(201), FixtureId(202), FixtureId(104)];
    if outputs {
        state.tab = Tab::Outputs;
        state.universe = Some(1);
    }
}
