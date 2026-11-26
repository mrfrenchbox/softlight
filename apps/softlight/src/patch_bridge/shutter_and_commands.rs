//! A fixture without a dimmer, whose light is only its shutter, with
//! several command channels (reset, a general reset, lamp control) and an
//! automatic programme: the blackout and the master at 0 close its
//! shutter, a command reaches its own channel only, command channels never
//! become rows of their own.

use super::*;
use crate::fixtures::Attribute as A;
use crate::real_types::courses::unit;
use sl_show::Position;

/// A GDTF file read as the add dialog reads it.
fn read(channels: &str) -> sl_show::FixtureType {
    let xml = format!(r#"<GDTF><FixtureType Name="Lampe" Manufacturer="Test"><DMXModes><DMXMode Name="M"><DMXChannels>{channels}</DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#);
    sl_gdtf::description::parse(&xml).unwrap().fixture_type
}

/// One channel at `offset` with the functions `functions` (name, from).
fn channel(offset: u16, attribute: &str, functions: &[(&str, u8)]) -> String {
    let functions: String = functions.iter().map(|(name, from)| format!(r#"<ChannelFunction Name="{name}" DMXFrom="{from}/1"/>"#)).collect();
    format!(r#"<DMXChannel DMXBreak="1" Offset="{offset}"><LogicalChannel Attribute="{attribute}">{functions}</LogicalChannel></DMXChannel>"#)
}

/// A lamp fixture: shutter (closed, open), Control1, a general reset,
/// lamp control and an automatic programme.
fn lamp() -> sl_show::FixtureType {
    read(&[
        channel(1, "Shutter1", &[("Closed", 0), ("Open", 128)]),
        channel(2, "Control1", &[("Rien", 0), ("Reset", 200)]),
        channel(3, "FixtureGlobalReset", &[("Rien", 0), ("Reset général", 128)]),
        channel(4, "LampControl", &[("Éteinte", 0), ("Allumée", 100)]),
        channel(5, "Effects1", &[("Aucun", 0), ("Programme", 10)]),
    ]
    .concat())
}

/// A show with one fixture of `ty` at U1.001, synced.
fn rig(ty: sl_show::FixtureType) -> (Show, sl_show::Show) {
    let mut show = Show::empty(std::path::Path::new("pas-de-materiaux"));
    let mut patch = sl_show::Show::new();
    patch.apply(Command::AddType(ty)).unwrap();
    let ty = patch.patch().types.len() - 1;
    let fixture = Fixture { id: FixtureId(3), name: "Lampe".to_owned(), fixture_type: ty, mode: 0, address: Some(Address { universe: 1, channel: 1 }), position: Position::default() };
    add(&mut show, &mut patch, vec![fixture], Kind::LedBar, &GroupChoice::Without).unwrap();
    crate::real_types::sync(&mut show, &patch);
    (show, patch)
}

/// The DMX values of channels 1 to 5.
fn levels(show: &Show, patch: &sl_show::Show) -> [u8; 5] {
    let frames = frames(show, patch, &crate::pixel_map::Sampled::default(), &mut Buffers::default());
    let at = |n: u16| frames.universe(1).and_then(|u| u.levels.get(n).ok()).unwrap_or(0);
    [at(1), at(2), at(3), at(4), at(5)]
}

#[test]
fn command_channels_are_commands_never_rows() {
    let (show, _) = rig(lamp());
    let real = show.real_types.of(0).unwrap();
    assert_eq!(real.extras, [sl_show::Attribute::Other("Effects1".to_owned())], "only the programme gets a row");
    assert!(real.attributes.has(A::Extra1) && !real.attributes.has(A::Extra2));
    let channels: Vec<String> = real.courses.controls.iter().map(|c| format!("{:?}", c.attribute)).collect();
    assert_eq!(channels.len(), 3, "{channels:?}");
}

#[test]
fn a_command_reaches_its_own_channel_only() {
    let (mut show, patch) = rig(lamp());
    let general = show.real_types.of(0).unwrap().courses.controls.iter().find(|c| c.commands[0].0 == "Reset général").unwrap().clone();
    show.aids.controls.start(3, &general.attribute, unit(general.commands[0].1), show.now);
    let [_, reset, global, lamp, _] = levels(&show, &patch);
    assert_eq!((reset, lamp), (0, 0), "the other command channels stay at rest");
    assert!(global >= 128, "{global}");
}

#[test]
fn the_blackout_and_the_master_close_a_shutter_only_fixture() {
    let (mut show, patch) = rig(lamp());
    assert!(levels(&show, &patch)[0] >= 128, "open by itself");
    show.blackout = true;
    assert!(levels(&show, &patch)[0] < 128, "closed by the blackout (0-127)");
    show.blackout = false;
    show.master = 0.0;
    assert!(levels(&show, &patch)[0] < 128, "closed by the master at 0");
}

#[test]
fn a_shutter_that_cannot_be_closed_is_never_forced_open() {
    let (show, patch) = rig(read(&channel(1, "Shutter1", &[("Strobe", 0), ("Open", 200)])));
    assert_eq!(levels(&show, &patch)[0], 0, "left at its resting value");
}
