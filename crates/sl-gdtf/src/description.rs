//! Reads `description.xml`, the heart of a GDTF file: the fixture's
//! names and its DMX modes. Tolerant on purpose: many files in use are
//! GDTF 1.0 or 1.1 and miss fields later versions made mandatory. A
//! missing value takes the standard's default, and anything odd becomes a
//! warning for the user rather than a refusal of the whole file.
//!
//! Called by `read_bytes` (`lib.rs`) once the text is out of the archive,
//! on the caller's thread. The whole document is parsed in memory.

use roxmltree::{Document, Node};
use sl_show::fixture_type::{Channel, Home, Mode, Resolution};
use sl_show::FixtureType;

use crate::GdtfError;
use crate::attributes::attribute;

/// What a description gave, and what the user should know about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    /// The type, with every mode softlight can offer.
    pub fixture_type: FixtureType,
    /// What was skipped or changed, in French, one line each: the add
    /// dialog shows them.
    pub warnings: Vec<String>,
}

/// Reads the text of a `description.xml`.
pub fn parse(xml: &str) -> Result<Description, GdtfError> {
    let document = Document::parse(xml).map_err(|e| GdtfError::Xml(e.to_string()))?;
    let fixture = document.descendants().find(|n| n.has_tag_name("FixtureType")).ok_or(GdtfError::NoFixtureType)?;
    let name = fixture.attribute("Name").or_else(|| fixture.attribute("LongName")).unwrap_or("Sans nom").to_owned();
    let manufacturer = fixture.attribute("Manufacturer").unwrap_or("Inconnu").to_owned();
    let mut warnings = Vec::new();
    let mut modes = Vec::new();
    let repeated = repeated_geometries(fixture);
    for node in fixture.descendants().filter(|n| n.has_tag_name("DMXMode")) {
        let mode = read_mode(node, &mut warnings);
        // A mode is only offered when it can be patched, saved and opened
        // again exactly: a wrong footprint is worse than a missing mode.
        if mode.channels.is_empty() {
            warnings.push(format!("mode « {} » : aucun canal DMX, il n'est pas proposé", mode.name));
        } else if uses_repeated_cells(node, &repeated) {
            warnings.push(format!("mode « {} » : cellules répétées (pixels d'une barre, GeometryReference) pas encore lues, mode non proposé", mode.name));
        } else if let Err(why) = mode.check() {
            warnings.push(format!("mode « {} » : {why} (adresses de canaux que softlight ne lit pas encore), mode non proposé", mode.name));
        } else {
            modes.push(mode);
        }
    }
    if modes.is_empty() {
        return Err(GdtfError::NoModes);
    }
    Ok(Description { fixture_type: FixtureType { manufacturer, name, modes }, warnings })
}

/// Reads one `DMXMode`: its channels in file order, virtual ones (no DMX
/// offset) skipped. Channels on a later DMX break or past slot 512 are
/// left out with a warning; `Overwrite` channels are kept here and judged
/// by `parse` (`uses_repeated_cells`).
fn read_mode(mode: Node<'_, '_>, warnings: &mut Vec<String>) -> Mode {
    let name = mode.attribute("Name").unwrap_or("Mode").to_owned();
    let mut channels = Vec::new();
    let mut skipped_breaks = 0;
    let mut out_of_range = 0;
    for channel in mode.descendants().filter(|n| n.has_tag_name("DMXChannel")) {
        if channel.attribute("DMXBreak").is_some_and(|b| b.trim() != "1" && b.trim() != "Overwrite") {
            skipped_breaks += 1;
            continue;
        }
        let Some(offsets) = offsets(channel.attribute("Offset"), &name, warnings) else { continue }; // Virtual channel.
        let read = read_channel(channel, &offsets, &name, warnings);
        let end = u32::from(read.offset) + u32::from(read.resolution.width());
        if end > u32::from(sl_dmx::DMX_SLOT_COUNT) {
            out_of_range += 1;
            continue;
        }
        channels.push(read);
    }
    if skipped_breaks > 0 {
        warnings.push(format!("mode « {name} » : {skipped_breaks} canal(aux) sur une autre adresse (DMXBreak) ne sont pas encore gérés"));
    }
    if out_of_range > 0 {
        warnings.push(format!("mode « {name} » : {out_of_range} canal(aux) au-delà du canal 512 ignorés"));
    }
    let repeated = repeated_attributes(&channels);
    if repeated > 0 {
        warnings.push(format!("mode « {name} » : {repeated} canaux répètent un attribut (pixels, cellules) ; ils prennent la même valeur pour l'instant"));
    }
    Mode { name, channels }
}

/// The channel numbers of a DMX channel: "3" (8 bits), "2,3" (16 bits).
/// Empty or "None": a virtual channel with no DMX. A number that cannot be
/// read makes the whole channel virtual, with a warning, rather than
/// guessing where it sits.
fn offsets(text: Option<&str>, mode: &str, warnings: &mut Vec<String>) -> Option<Vec<u16>> {
    let text = text?.trim();
    if text.is_empty() || text.eq_ignore_ascii_case("none") {
        return None;
    }
    let values: Option<Vec<u16>> = text.split(',').map(|v| v.trim().parse::<u16>().ok().filter(|v| *v > 0)).collect();
    if values.is_none() {
        warnings.push(format!("mode « {mode} » : adresse de canal illisible « {text} », canal ignoré"));
    }
    values.filter(|v| !v.is_empty())
}

/// One DMX channel: its attribute, 8 or 16 bits, and resting value.
/// `offsets` holds at least one value above 0 (see [`offsets`]).
fn read_channel(channel: Node<'_, '_>, offsets: &[u16], mode: &str, warnings: &mut Vec<String>) -> Channel {
    let logical = channel.children().find(|n| n.has_tag_name("LogicalChannel"));
    let gdtf_attribute = logical.and_then(|l| l.attribute("Attribute")).unwrap_or("NoFeature");
    let resolution = if offsets.len() >= 2 { Resolution::Fine } else { Resolution::Coarse };
    if offsets.len() > 2 {
        warnings.push(format!("mode « {mode} » : « {gdtf_attribute} » sur {} octets est lu sur 16 bits", offsets.len()));
    }
    let function = initial_function(channel, logical);
    let default = function.and_then(|f| f.attribute("Default")).or_else(|| channel.attribute("Default"));
    let home = match default.map(|d| (d, parse_dmx_value(d))) {
        Some((_, Some(home))) => home,
        Some((text, None)) => {
            warnings.push(format!("mode « {mode} » : valeur de repos « {text} » illisible pour « {gdtf_attribute} », 0 utilisé"));
            Home::ZERO
        }
        None => Home::ZERO,
    };
    let offset = offsets.first().map_or(0, |first| first.saturating_sub(1));
    Channel { attribute: attribute(gdtf_attribute), offset, resolution, home }
}

/// The channel function in force at start-up: the one `InitialFunction`
/// names ("Channel.LogicalChannel.Function", the function's own name may
/// hold dots), searched in every logical channel, else the first function.
fn initial_function<'a, 'input>(channel: Node<'a, 'input>, logical: Option<Node<'a, 'input>>) -> Option<Node<'a, 'input>> {
    let wanted = channel.attribute("InitialFunction").and_then(|f| f.splitn(3, '.').nth(2));
    let named = wanted.and_then(|w| {
        channel
            .children()
            .filter(|n| n.has_tag_name("LogicalChannel"))
            .flat_map(|l| l.children())
            .find(|f| f.has_tag_name("ChannelFunction") && f.attribute("Name") == Some(w))
    });
    named.or_else(|| logical?.children().find(|n| n.has_tag_name("ChannelFunction")))
}

/// A GDTF DMX value "value/bytes" (or a plain 8-bit number) as a resting
/// value. Out-of-range values are clamped.
fn parse_dmx_value(text: &str) -> Option<Home> {
    let (value, bytes) = match text.split_once('/') {
        Some((v, b)) => (v.trim().parse::<u64>().ok()?, b.trim().parse::<u32>().ok()?),
        None => (text.trim().parse::<u64>().ok()?, 1),
    };
    let max = 256u64.checked_pow(bytes.clamp(1, 4))? - 1;
    let unit = value.min(max) as f64 / max as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65535 after clamping
    let exact = (unit * f64::from(u16::MAX)).round() as u16;
    Some(Home::exact(exact))
}

/// The geometries a `GeometryReference` repeats (an LED bar's pixel, a
/// multi-head's head): their channels describe one cell, placed again for
/// each reference by its `Break`, which softlight does not read yet.
fn repeated_geometries<'a>(fixture: Node<'a, '_>) -> std::collections::HashSet<&'a str> {
    fixture.descendants().filter(|n| n.has_tag_name("GeometryReference")).filter_map(|n| n.attribute("Geometry")).collect()
}

/// Whether a mode has channels of a repeated cell: on a repeated geometry,
/// or placed by each reference's break ("Overwrite").
fn uses_repeated_cells(mode: Node<'_, '_>, repeated: &std::collections::HashSet<&str>) -> bool {
    mode.descendants()
        .filter(|n| n.has_tag_name("DMXChannel"))
        .any(|c| c.attribute("DMXBreak").is_some_and(|b| b.trim() == "Overwrite") || c.attribute("Geometry").is_some_and(|g| repeated.contains(g)))
}

/// How many channels repeat an attribute seen earlier in the mode.
fn repeated_attributes(channels: &[Channel]) -> usize {
    let mut seen = std::collections::HashSet::new();
    channels.iter().filter(|c| !seen.insert(&c.attribute)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sl_show::Attribute;

    const MOVING_HEAD: &str = r#"<?xml version="1.0"?>
    <GDTF DataVersion="1.2"><FixtureType Name="Beam 1" Manufacturer="Exemple">
      <DMXModes><DMXMode Name="Standard"><DMXChannels>
        <DMXChannel DMXBreak="1" Offset="1" InitialFunction="Beam_Dimmer.Dimmer.Dimmer 1">
          <LogicalChannel Attribute="Dimmer"><ChannelFunction Name="Dimmer 1" Default="0/1"/></LogicalChannel>
        </DMXChannel>
        <DMXChannel DMXBreak="1" Offset="2,3" InitialFunction="Yoke_Pan.Pan.Pan 1">
          <LogicalChannel Attribute="Pan"><ChannelFunction Name="Pan 1" Default="32768/2"/></LogicalChannel>
        </DMXChannel>
        <DMXChannel DMXBreak="1" Offset="" InitialFunction="Beam_Dimmer.Dimmer.Virtual">
          <LogicalChannel Attribute="Dimmer"><ChannelFunction Name="Virtual" Default="0/4"/></LogicalChannel>
        </DMXChannel>
        <DMXChannel DMXBreak="1" Offset="4" InitialFunction="Shutter.Shutter1.Open">
          <LogicalChannel Attribute="Shutter1">
            <ChannelFunction Name="Closed" Default="0/1"/>
            <ChannelFunction Name="Open" Default="255/1"/>
          </LogicalChannel>
        </DMXChannel>
      </DMXChannels></DMXMode></DMXModes>
    </FixtureType></GDTF>"#;

    #[test]
    fn modes_channels_and_resolutions_are_read() {
        let d = parse(MOVING_HEAD).unwrap();
        assert_eq!(d.fixture_type.name, "Beam 1");
        assert_eq!(d.fixture_type.manufacturer, "Exemple");
        let mode = &d.fixture_type.modes[0];
        assert_eq!(mode.footprint(), 4, "the virtual dimmer takes no channel");
        let pan = mode.channel(&Attribute::Pan).unwrap();
        assert_eq!((pan.offset, pan.resolution), (1, Resolution::Fine));
        assert!((pan.home.unit() - 0.5).abs() < 1e-3);
        assert!(d.warnings.is_empty());
    }

    #[test]
    fn the_initial_function_gives_the_resting_value() {
        let d = parse(MOVING_HEAD).unwrap();
        let shutter = d.fixture_type.modes[0].channel(&Attribute::Shutter).unwrap();
        assert_eq!(shutter.home, Home::FULL, "starts open, the function named by InitialFunction");
    }

    #[test]
    fn gdtf_1_0_defaults_on_the_channel_are_read() {
        let xml = r#"<GDTF DataVersion="1.0"><FixtureType Name="Old"><DMXModes><DMXMode Name="M"><DMXChannels>
            <DMXChannel DMXBreak="1" Offset="1" Default="128/1"><LogicalChannel Attribute="Tilt"><ChannelFunction DMXFrom="0/1"/></LogicalChannel></DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        let tilt = d.fixture_type.modes[0].channel(&Attribute::Tilt).unwrap();
        assert!((tilt.home.unit() - 128.0 / 255.0).abs() < 1e-3);
        assert_eq!(d.fixture_type.manufacturer, "Inconnu", "missing fields take defaults");
    }

    #[test]
    fn repeated_attributes_and_other_breaks_become_warnings() {
        let xml = r#"<GDTF><FixtureType Name="Bar"><DMXModes><DMXMode Name="Pixels"><DMXChannels>
            <DMXChannel DMXBreak="1" Offset="1"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
            <DMXChannel DMXBreak="1" Offset="2"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
            <DMXChannel DMXBreak="2" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes[0].footprint(), 2);
        assert_eq!(d.warnings.len(), 2, "{:?}", d.warnings);
    }

    #[test]
    fn broken_files_are_refused_with_a_reason() {
        assert!(matches!(parse("<pas du xml"), Err(GdtfError::Xml(_))));
        assert_eq!(parse("<GDTF/>"), Err(GdtfError::NoFixtureType));
        assert_eq!(parse(r#"<GDTF><FixtureType Name="X"/></GDTF>"#), Err(GdtfError::NoModes));
    }

    fn one_channel(offset: &str, extra: &str) -> String {
        format!(
            r#"<GDTF><FixtureType Name="X"><DMXModes><DMXMode Name="M"><DMXChannels>
            <DMXChannel DMXBreak="1" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
            <DMXChannel DMXBreak="1" Offset="{offset}" {extra}><LogicalChannel Attribute="Pan"/></DMXChannel>
            </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#
        )
    }

    #[test]
    fn channels_past_512_are_dropped_instead_of_wrapping() {
        for offset in ["65535,65535", "512,513", "600"] {
            let d = parse(&one_channel(offset, "")).unwrap();
            assert_eq!(d.fixture_type.modes[0].footprint(), 1, "{offset}");
            assert_eq!(d.warnings.len(), 1, "{offset}: {:?}", d.warnings);
        }
        assert_eq!(parse(&one_channel("511,512", "")).unwrap().fixture_type.modes[0].footprint(), 512);
    }

    #[test]
    fn unreadable_offsets_and_defaults_are_reported() {
        for offset in ["abc", "1,x", "x,3"] {
            let d = parse(&one_channel(offset, "")).unwrap();
            assert!(d.fixture_type.modes[0].channel(&Attribute::Pan).is_none(), "{offset}");
            assert_eq!(d.warnings.len(), 1, "{offset}: {:?}", d.warnings);
        }
        let d = parse(&one_channel("2", r#"Default="beaucoup""#)).unwrap();
        assert_eq!(d.warnings.len(), 1, "{:?}", d.warnings);
    }

    #[test]
    fn a_mode_whose_channels_overlap_is_not_offered() {
        // A 16-bit pan whose fine byte sits on channel 3 while the tilt
        // uses channel 2: read the usual way, two channels share a slot,
        // and a show using it could never be opened again.
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes>
            <DMXMode Name="Ecarte"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1,3"><LogicalChannel Attribute="Pan"/></DMXChannel>
              <DMXChannel DMXBreak="1" Offset="2"><LogicalChannel Attribute="Tilt"/></DMXChannel>
            </DMXChannels></DMXMode>
            <DMXMode Name="Simple"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
            </DMXChannels></DMXMode>
        </DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes.len(), 1);
        assert_eq!(d.fixture_type.modes[0].name, "Simple");
        assert!(d.warnings.iter().any(|w| w.contains("Ecarte")), "{:?}", d.warnings);
    }

    #[test]
    fn a_mode_with_repeated_cells_is_not_offered_yet() {
        // An LED bar: one cell's channels, repeated by GeometryReference.
        // Read as plain channels its footprint would be one cell's.
        let xml = r#"<GDTF><FixtureType Name="Barre">
            <Geometries><Geometry Name="Corps">
              <GeometryReference Name="Pixel 1" Geometry="Pixel"><Break DMXOffset="1" DMXBreak="1"/></GeometryReference>
              <GeometryReference Name="Pixel 2" Geometry="Pixel"><Break DMXOffset="4" DMXBreak="1"/></GeometryReference>
            </Geometry></Geometries>
            <DMXModes>
            <DMXMode Name="Pixels"><DMXChannels>
              <DMXChannel DMXBreak="Overwrite" Offset="1" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="2" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_G"/></DMXChannel>
            </DMXChannels></DMXMode>
            <DMXMode Name="Une couleur"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1" Geometry="Corps"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
            </DMXChannels></DMXMode>
        </DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Une couleur"]);
        assert!(d.warnings.iter().any(|w| w.contains("Pixels") && w.contains("cellules")), "{:?}", d.warnings);
    }

    #[test]
    fn a_function_name_with_dots_is_found() {
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes><DMXMode Name="M"><DMXChannels>
            <DMXChannel DMXBreak="1" Offset="1" InitialFunction="Head_Shutter.Shutter1.Strobe 1.5 Hz">
              <LogicalChannel Attribute="Shutter1"><ChannelFunction Name="Closed" Default="0/1"/></LogicalChannel>
              <LogicalChannel Attribute="Shutter1"><ChannelFunction Name="Strobe 1.5 Hz" Default="200/1"/></LogicalChannel>
            </DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes[0].channels[0].home, parse_dmx_value("200/1").unwrap());
    }

    #[test]
    fn an_empty_mode_is_reported() {
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes>
            <DMXMode Name="Vide"><DMXChannels/></DMXMode>
            <DMXMode Name="M"><DMXChannels><DMXChannel DMXBreak="1" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel></DMXChannels></DMXMode>
        </DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes.len(), 1);
        assert_eq!(d.warnings.len(), 1);
    }

    #[test]
    fn many_channels_are_read_quickly() {
        // 20 000 channels on 512 slots: read fast, then refused since
        // channels share slots (the only mode is not offered).
        let channels: String = (0..20_000).map(|i| format!(r#"<DMXChannel DMXBreak="1" Offset="{}"><LogicalChannel Attribute="A{i}"/></DMXChannel>"#, i % 512 + 1)).collect();
        let xml = format!(r#"<GDTF><FixtureType Name="X"><DMXModes><DMXMode Name="M"><DMXChannels>{channels}</DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#);
        let start = std::time::Instant::now();
        let result = parse(&xml);
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        assert_eq!(result, Err(GdtfError::NoModes));
    }

    #[test]
    fn dmx_values_of_any_width_become_resting_values() {
        assert_eq!(parse_dmx_value("255/1"), Some(Home::FULL));
        assert_eq!(parse_dmx_value("0/4"), Some(Home::ZERO));
        assert_eq!(parse_dmx_value("4294967295/4"), Some(Home::FULL));
        assert_eq!(parse_dmx_value("300/1"), Some(Home::FULL), "clamped");
        assert_eq!(parse_dmx_value("abc"), None);
    }
}
