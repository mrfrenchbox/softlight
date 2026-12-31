//! Reads `description.xml`, the heart of a GDTF file: the fixture's
//! names and its DMX modes. Tolerant on purpose: many files in use are
//! GDTF 1.0 or 1.1 and miss fields later versions made mandatory. A
//! missing value takes the standard's default, and anything odd becomes a
//! warning for the user rather than a refusal of the whole file.
//!
//! Pixel modes (an LED bar, a multi-head): the channels of a repeated
//! geometry describe one cell, placed again by each `GeometryReference`
//! (`geometry.rs`); the mode lists the whole fixture's channels, then each
//! cell's, numbered 1, 2… in the order of their addresses. A mode whose
//! cells cannot be told, or with a channel of the fixture past slot 512, is
//! refused with its reason.
//!
//! Called by `read_bytes` (`lib.rs`) once the text is out of the archive,
//! on the caller's thread. The whole document is parsed in memory.

use std::collections::HashSet;

use roxmltree::{Document, Node};
use sl_show::FixtureType;
use sl_show::fixture_type::{Channel, Home, MAX_CELLS, Mode, Resolution};

use crate::GdtfError;
use crate::attributes::attribute;
use crate::cells::{Cells, ChannelBreak};
use crate::functions::Context;
use crate::geometry::Geometries;

/// What a description gave, and what the user should know about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    /// The type, with every mode softlight can offer.
    pub fixture_type: FixtureType,
    /// What was skipped or changed, in French, one line each: the add
    /// dialog shows them.
    pub warnings: Vec<String>,
    /// How far and how fast it turns, as far as the file says
    /// (`motion.rs`).
    pub motion: crate::motion::Motion,
    /// The file describes a laser (a `<Laser>` geometry): the add dialog
    /// ticks « C'est un laser » for it.
    pub laser: bool,
}

/// Reads the text of a `description.xml`, without the archive: wheels keep
/// their slots' names and colours, not their pictures.
pub fn parse(xml: &str) -> Result<Description, GdtfError> {
    parse_with_media(xml, &mut |_| None)
}

/// Reads the text of a `description.xml`; `media` gives the bytes of
/// another file of the archive by its path (`wheels/image_0001.png`).
pub fn parse_with_media(xml: &str, media: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Description, GdtfError> {
    let document = Document::parse(xml).map_err(|e| GdtfError::Xml(e.to_string()))?;
    let fixture = document.descendants().find(|n| n.has_tag_name("FixtureType")).ok_or(GdtfError::NoFixtureType)?;
    let name = fixture.attribute("Name").or_else(|| fixture.attribute("LongName")).unwrap_or("Sans nom").to_owned();
    let manufacturer = fixture.attribute("Manufacturer").unwrap_or("Inconnu").to_owned();
    let mut warnings = Vec::new();
    let mut modes = Vec::new();
    let geometries = Geometries::read(fixture);
    let wheels = crate::wheels::read(fixture, media, &mut warnings);
    let context = Context::read(fixture, &wheels);
    let mut refused = Vec::new();
    for node in fixture.descendants().filter(|n| n.has_tag_name("DMXMode")) {
        let mode_name = node.attribute("Name").unwrap_or("Mode");
        // A mode is only offered when it can be patched, saved and opened
        // again exactly: a wrong footprint is worse than a missing mode.
        match read_mode(mode_name, node, (&geometries, &context), &mut warnings).and_then(usable) {
            Ok(mode) => modes.push(mode),
            Err(why) => refused.push(format!("mode « {mode_name} » : {why}, mode non proposé")),
        }
    }
    if modes.is_empty() {
        return Err(GdtfError::NoModes(refused));
    }
    warnings.extend(refused);
    let motion = crate::motion::read(fixture);
    let laser = fixture.descendants().any(|n| n.has_tag_name("Laser"));
    Ok(Description { fixture_type: FixtureType { manufacturer, name, modes, wheels }, warnings, motion, laser })
}

/// A mode read, if softlight can offer it; otherwise why not.
fn usable(mode: Mode) -> Result<Mode, String> {
    if mode.channels.is_empty() {
        return Err("aucun canal DMX".to_owned());
    }
    mode.check().map_err(|why| format!("{why} (adresses de canaux que softlight ne lit pas encore)"))?;
    Ok(mode)
}

/// Reads one `DMXMode`: the whole fixture's channels in file order, then
/// each cell's, placed by the references under the mode's root geometry
/// (`Cells`). Virtual channels (no DMX offset) are skipped; what cannot be
/// read is left out with a warning, unless the mode would then not be the
/// fixture's: the reason is returned.
fn read_mode(name: &str, mode: Node<'_, '_>, (geometries, context): (&Geometries<'_, '_>, &Context<'_>), warnings: &mut Vec<String>) -> Result<Mode, String> {
    let expanded = geometries.expand(mode.attribute("Geometry")).map_err(|why| why.to_string())?;
    let repeated: HashSet<&str> = expanded.cells.iter().map(|r| r.geometry).chain(expanded.groups.iter().copied()).collect();
    let mut cells = Cells::new(expanded.cells.len());
    for channel in mode.descendants().filter(|n| n.has_tag_name("DMXChannel")) {
        let on = ChannelBreak::read(channel.attribute("DMXBreak"));
        let of_cell = channel.attribute("Geometry").and_then(|g| geometries.repeated_of(g, &repeated));
        if of_cell.is_some_and(|g| expanded.groups.contains(g)) {
            return Err("cellules imbriquées avec des canaux à chaque niveau (GeometryReference), pas encore lues".to_owned());
        }
        if of_cell.is_none() && !cells.reads_whole(on) {
            continue;
        }
        let Some(offsets) = offsets(channel.attribute("Offset"), name, warnings) else { continue }; // Virtual channel.
        let read = read_channel(channel, &offsets, (name, context), warnings);
        match of_cell {
            Some(geometry) => cells.repeat(&read, on, geometry, &expanded.cells),
            None => cells.add_whole(read),
        }
    }
    if cells.beyond > 0 {
        return Err(format!("{} canal(aux) du projecteur au-delà du canal 512", cells.beyond));
    }
    report(name, &cells, expanded.left_out, warnings);
    let channels = cells.finish();
    let repeated = repeated_attributes(&channels);
    if repeated > 0 {
        warnings.push(format!("mode « {name} » : {repeated} canaux répètent un attribut de la même cellule ; ils prennent la même valeur"));
    }
    Ok(Mode { name: name.to_owned(), channels })
}

/// What reading a mode left out, one line per kind. `left_out`: the mode
/// has more references than a universe can hold cells.
fn report(name: &str, cells: &Cells, left_out: bool, warnings: &mut Vec<String>) {
    let cut = cells.cut_cells();
    let lines = [
        (cells.other_breaks, format!("{} canal(aux) sur une autre adresse (DMXBreak) ne sont pas encore gérés", cells.other_breaks)),
        (cut, format!("{cut} pixel(s) au-delà du canal 512 ignorés")),
        (cells.unplaced, format!("{} canal(aux) de pixel sans adresse (Break de la GeometryReference absent ou illisible) ignorés", cells.unplaced)),
        (cells.overwrite_alone, format!("{} canal(aux) « Overwrite » hors de toute GeometryReference, lus à l'adresse du projecteur", cells.overwrite_alone)),
        (usize::from(left_out), format!("plus de {MAX_CELLS} pixels (GeometryReference) : les suivants sont ignorés")),
    ];
    for (_, line) in lines.into_iter().filter(|(count, _)| *count > 0) {
        warnings.push(format!("mode « {name} » : {line}"));
    }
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
fn read_channel(channel: Node<'_, '_>, offsets: &[u16], (mode, context): (&str, &Context<'_>), warnings: &mut Vec<String>) -> Channel {
    let logical = channel.children().find(|n| n.has_tag_name("LogicalChannel"));
    let gdtf_attribute = logical.and_then(|l| l.attribute("Attribute")).unwrap_or("NoFeature");
    let resolution = match offsets {
        [coarse, fine, ..] if coarse.checked_add(1) == Some(*fine) => Resolution::Fine,
        [_, fine, ..] => Resolution::Split(fine.saturating_sub(1)),
        _ => Resolution::Coarse,
    };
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
    // A repeated cell's channels get their cell when placed (`Cells`).
    let functions = crate::functions::read(channel, resolution, context, mode, warnings);
    Channel { functions, ..Channel::plain(attribute(gdtf_attribute), offset, resolution, home, 0) }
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
pub(crate) fn parse_dmx_value(text: &str) -> Option<Home> {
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

/// How many channels repeat an attribute seen earlier in the same cell of
/// the mode.
fn repeated_attributes(channels: &[Channel]) -> usize {
    let mut seen = HashSet::new();
    channels.iter().filter(|c| !seen.insert((c.cell, &c.attribute))).count()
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
    fn a_laser_geometry_makes_it_a_laser() {
        assert!(!parse(MOVING_HEAD).unwrap().laser);
        let laser = MOVING_HEAD.replace("<DMXModes>", r#"<Geometries><Geometry Name="Corps"><Laser Name="Laser" ColorType="RGB"/></Geometry></Geometries><DMXModes>"#);
        assert!(parse(&laser).unwrap().laser);
    }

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
        assert_eq!(parse(r#"<GDTF><FixtureType Name="X"/></GDTF>"#), Err(GdtfError::NoModes(Vec::new())));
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
    fn a_channel_of_the_fixture_past_512_refuses_its_mode_instead_of_wrapping() {
        // Dropped, the mode's footprint would be wrong.
        for offset in ["65535,65535", "512,513", "600"] {
            let refused = parse(&one_channel(offset, ""));
            assert!(matches!(&refused, Err(GdtfError::NoModes(reasons)) if reasons.len() == 1 && reasons[0].contains("au-delà du canal 512")), "{offset}: {refused:?}");
            assert!(refused.unwrap_err().to_string().contains("mode « M »"), "{offset}: the reason is told");
        }
        assert_eq!(parse(&one_channel("511,512", "")).unwrap().fixture_type.modes[0].footprint(), 512);
        // Another mode of the file is still offered, with the warning.
        let one_good = one_channel("600", "").replace("</DMXModes>", r#"<DMXMode Name="Simple"><DMXChannels><DMXChannel DMXBreak="1" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel></DMXChannels></DMXMode></DMXModes>"#);
        let d = parse(&one_good).unwrap();
        assert_eq!(modes(&d), [("Simple", 1, 0)]);
        assert!(d.warnings.iter().any(|w| w.contains("mode « M »") && w.contains("512") && w.contains("non proposé")), "{:?}", d.warnings);
    }

    #[test]
    fn a_channel_of_the_fixture_past_512_refuses_a_pixel_mode_too() {
        let bar = bar(4).replace(r#"DMXBreak="1" Offset="1" Geometry="Corps"><LogicalChannel Attribute="Dimmer"/>"#, r#"DMXBreak="1" Offset="600" Geometry="Corps"><LogicalChannel Attribute="Dimmer"/>"#);
        let d = parse(&bar).unwrap();
        assert!(modes(&d).iter().all(|(name, ..)| *name != "Pixels"), "{:?}", modes(&d));
        assert!(d.warnings.iter().any(|w| w.contains("Pixels") && w.contains("512") && w.contains("non proposé")), "{:?}", d.warnings);
    }

    #[test]
    fn pixels_are_numbered_by_their_address_not_by_the_order_of_the_file() {
        // The references written from the last to the first.
        let backwards = bar(8);
        let first = backwards.find("<GeometryReference Name=\"Pixel 1\"").unwrap();
        let end = first + backwards[first..].find("</Geometry>").unwrap();
        let references: Vec<&str> = backwards[first..end].split_inclusive("</GeometryReference>").collect();
        let reversed: String = references.iter().rev().copied().collect();
        let backwards = format!("{}{reversed}{}", &backwards[..first], &backwards[end..]);
        let d = parse(&backwards).unwrap();
        let pixels = &d.fixture_type.modes[0];
        let reds: Vec<(u16, u16)> = pixels.channels.iter().filter(|c| c.attribute == Attribute::Red).map(|c| (c.cell, c.offset)).collect();
        assert_eq!(reds, (1..=8).map(|cell| (cell, 1 + (cell - 1) * 3)).collect::<Vec<_>>(), "as if written in order");
    }

    /// A bar of two segments of two RGB pixels each, behind a dimmer: the
    /// body repeats the segment, the segment the pixel. Segment 2 starts 6
    /// channels after segment 1, its pixels 3 channels apart.
    fn segments() -> String {
        r#"<GDTF><FixtureType Name="Barre segmentée">
        <Geometries>
          <Geometry Name="Corps">
            <GeometryReference Name="S1" Geometry="Segment"><Break DMXOffset="2" DMXBreak="1"/></GeometryReference>
            <GeometryReference Name="S2" Geometry="Segment"><Break DMXOffset="8" DMXBreak="1"/></GeometryReference>
          </Geometry>
          <Geometry Name="Segment">
            <GeometryReference Name="P1" Geometry="Pixel"><Break DMXOffset="1" DMXBreak="1"/></GeometryReference>
            <GeometryReference Name="P2" Geometry="Pixel"><Break DMXOffset="4" DMXBreak="1"/></GeometryReference>
          </Geometry>
          <Geometry Name="Pixel"/>
        </Geometries>
        <DMXModes><DMXMode Name="Pixels" Geometry="Corps"><DMXChannels>
          <DMXChannel DMXBreak="1" Offset="1" Geometry="Corps"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
          <DMXChannel DMXBreak="Overwrite" Offset="1" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
          <DMXChannel DMXBreak="Overwrite" Offset="2" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_G"/></DMXChannel>
          <DMXChannel DMXBreak="Overwrite" Offset="3" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_B"/></DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#
            .to_owned()
    }

    #[test]
    fn pixels_inside_repeated_segments_are_placed_by_both() {
        let d = parse(&segments()).unwrap();
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        assert_eq!(modes(&d), [("Pixels", 13, 4)], "a dimmer and 2 × 2 pixels of 3 channels");
        let reds: Vec<(u16, u16)> = d.fixture_type.modes[0].channels.iter().filter(|c| c.attribute == Attribute::Red).map(|c| (c.cell, c.offset)).collect();
        // Segment 1 at 2: pixels at 2 and 5 (1-based); segment 2 at 8: 8 and 11.
        assert_eq!(reds, [(1, 1), (2, 4), (3, 7), (4, 10)]);
        assert_eq!(d.fixture_type.modes[0].check(), Ok(()));
    }

    #[test]
    fn segments_with_channels_of_their_own_refuse_the_mode_and_say_so() {
        let own_dimmer = segments().replace("</DMXChannels>", r#"<DMXChannel DMXBreak="Overwrite" Offset="4" Geometry="Segment"><LogicalChannel Attribute="Dimmer"/></DMXChannel></DMXChannels>"#);
        let refused = parse(&own_dimmer);
        assert!(matches!(&refused, Err(GdtfError::NoModes(reasons)) if reasons[0].contains("imbriquées")), "{refused:?}");
        assert!(refused.unwrap_err().to_string().contains("cellules imbriquées"), "told to the user, never read as one pixel");
    }

    #[test]
    fn a_file_that_repeats_itself_is_refused_quickly() {
        let start = std::time::Instant::now();
        // The segment repeats itself: no innermost repetition.
        let endless = segments().replace(r#"<GeometryReference Name="P1" Geometry="Pixel">"#, r#"<GeometryReference Name="P1" Geometry="Segment">"#);
        let refused = parse(&endless);
        assert!(matches!(&refused, Err(GdtfError::NoModes(reasons)) if reasons[0].contains("niveaux")), "{refused:?}");
        // So many references inside references that counting them is slow.
        let many: String = (0..400).map(|i| format!(r#"<GeometryReference Name="R{i}" Geometry="Niveau B"><Break DMXOffset="1" DMXBreak="1"/></GeometryReference>"#)).collect();
        let inner: String = (0..400).map(|i| format!(r#"<GeometryReference Name="I{i}" Geometry="Niveau C"><Break DMXOffset="1" DMXBreak="1"/></GeometryReference>"#)).collect();
        let xml = format!(
            r#"<GDTF><FixtureType Name="X"><Geometries><Geometry Name="A">{many}</Geometry><Geometry Name="Niveau B">{inner}</Geometry><Geometry Name="Niveau C"/></Geometries>
            <DMXModes><DMXMode Name="M" Geometry="A"><DMXChannels><DMXChannel DMXBreak="Overwrite" Offset="1" Geometry="Niveau C"><LogicalChannel Attribute="Dimmer"/></DMXChannel></DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#
        );
        let refused = parse(&xml);
        assert!(matches!(&refused, Err(GdtfError::NoModes(reasons)) if reasons[0].contains("trop de cellules")), "{refused:?}");
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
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
    fn fine_channels_apart_from_their_coarse_ones_are_read_where_they_are() {
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes><DMXMode Name="M"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1,3"><LogicalChannel Attribute="Pan"/></DMXChannel>
              <DMXChannel DMXBreak="1" Offset="2,4"><LogicalChannel Attribute="Tilt"/></DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        let slots: Vec<Vec<u16>> = d.fixture_type.modes[0].channels.iter().map(|c| c.slots().collect()).collect();
        assert_eq!((slots, d.warnings.len()), (vec![vec![0, 2], vec![1, 3]], 0));
    }

    #[test]
    fn a_mode_whose_channels_overlap_is_not_offered() {
        // Two channels share a slot: a show using this mode could never be
        // opened again.
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes>
            <DMXMode Name="Ecarte"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1,2"><LogicalChannel Attribute="Pan"/></DMXChannel>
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

    /// An LED bar as GDTF Builder writes them: a master dimmer on the body,
    /// then one pixel's red, green and blue (on the pixel's beam), repeated
    /// by a `GeometryReference` per pixel whose `Break` places it. Two
    /// roots: an 8-pixel mode and a 4-pixel mode (pixels by pairs) whose
    /// references must not mix; a mode of the whole bar in one colour.
    fn bar(pixels: u16) -> String {
        let reference = |root: &str, i: u16, offset: u16| format!(r#"<GeometryReference Name="{root} {i}" Geometry="Pixel" Position="{{1,0,0,0}}"><Break DMXOffset="{offset}" DMXBreak="1"/></GeometryReference>"#);
        let eight: String = (1..=pixels).map(|i| reference("Pixel", i, 2 + (i - 1) * 3)).collect();
        let four: String = (1..=pixels / 2).map(|i| reference("Paire", i, 1 + (i - 1) * 3)).collect();
        format!(
            r#"<GDTF DataVersion="1.2"><FixtureType Name="Barre" Manufacturer="Exemple">
            <Geometries>
              <Geometry Name="Corps">{eight}</Geometry>
              <Geometry Name="Corps paires">{four}</Geometry>
              <Geometry Name="Pixel"><Beam Name="Faisceau pixel"/></Geometry>
            </Geometries>
            <DMXModes>
            <DMXMode Name="Pixels" Geometry="Corps"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1" Geometry="Corps"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="1" Geometry="Faisceau pixel"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="2" Geometry="Faisceau pixel"><LogicalChannel Attribute="ColorAdd_G"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="3" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_B"/></DMXChannel>
            </DMXChannels></DMXMode>
            <DMXMode Name="Paires" Geometry="Corps paires"><DMXChannels>
              <DMXChannel DMXBreak="Overwrite" Offset="1" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="2" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_G"/></DMXChannel>
              <DMXChannel DMXBreak="Overwrite" Offset="3" Geometry="Pixel"><LogicalChannel Attribute="ColorAdd_B"/></DMXChannel>
            </DMXChannels></DMXMode>
            <DMXMode Name="Une couleur" Geometry="Corps"><DMXChannels>
              <DMXChannel DMXBreak="1" Offset="1" Geometry="Corps"><LogicalChannel Attribute="ColorAdd_R"/></DMXChannel>
            </DMXChannels></DMXMode>
        </DMXModes></FixtureType></GDTF>"#
        )
    }

    #[test]
    fn a_pixel_mode_places_each_cell_by_its_reference() {
        let d = parse(&bar(8)).unwrap();
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        let names: Vec<&str> = d.fixture_type.modes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Pixels", "Paires", "Une couleur"]);
        let pixels = &d.fixture_type.modes[0];
        assert_eq!((pixels.footprint(), pixels.cells()), (25, 8), "a dimmer and 8 RGB pixels");
        let at = |cell: u16, attribute: Attribute| pixels.channels.iter().find(|c| c.cell == cell && c.attribute == attribute).map(|c| c.offset);
        assert_eq!(at(0, Attribute::Dimmer), Some(0));
        assert_eq!(at(1, Attribute::Red), Some(1), "pixel 1 at its Break's DMXOffset (2), its red first");
        assert_eq!(at(1, Attribute::Blue), Some(3), "a channel on the referenced geometry itself");
        assert_eq!(at(8, Attribute::Blue), Some(24));
        assert_eq!(pixels.channels.iter().map(|c| c.cell).collect::<Vec<_>>()[..5], [0, 1, 1, 1, 2], "the whole bar, then pixel by pixel");
        let pairs = &d.fixture_type.modes[1];
        assert_eq!((pairs.footprint(), pairs.cells()), (12, 4), "only the references under its own root");
        assert_eq!(d.fixture_type.modes[2].cells(), 0);
    }

    #[test]
    fn cell_channels_without_an_address_are_reported() {
        // A reference without Break, one whose Break is unreadable, one on
        // another DMX break: their pixels are left out, with a warning.
        let xml = bar(4)
            .replace(r#"<Break DMXOffset="5" DMXBreak="1"/>"#, "")
            .replace(r#"<Break DMXOffset="8" DMXBreak="1"/>"#, r#"<Break DMXOffset="huit" DMXBreak="1"/>"#)
            .replace(r#"<Break DMXOffset="11" DMXBreak="1"/>"#, r#"<Break DMXOffset="11" DMXBreak="2"/>"#);
        let d = parse(&xml).unwrap();
        let pixels = &d.fixture_type.modes[0];
        assert_eq!(pixels.cells(), 1, "pixel 1 alone kept its address");
        assert!(d.warnings.iter().any(|w| w.contains("Pixels") && w.contains("sans adresse")), "{:?}", d.warnings);
        assert!(d.warnings.iter().any(|w| w.contains("Pixels") && w.contains("DMXBreak")), "{:?}", d.warnings);
    }

    #[test]
    fn dmx_offsets_may_name_a_universe() {
        use crate::geometry::dmx_address;
        assert_eq!(dmx_address("7"), Some(7));
        assert_eq!(dmx_address(" 2.5 "), Some(517), "universe 2, channel 5");
        assert_eq!(dmx_address("0"), None);
        assert_eq!(dmx_address("x"), None);
    }

    #[test]
    fn pixels_beyond_the_universe_are_left_out_whole_and_quickly() {
        // 2000 pixels of 3 channels after a dimmer: 170 fit in 512
        // channels; the 171st would be cut in two, so it goes too.
        let start = std::time::Instant::now();
        let d = parse(&bar(2000)).unwrap();
        assert!(start.elapsed() < std::time::Duration::from_secs(5));
        let pixels = &d.fixture_type.modes[0];
        assert_eq!((pixels.cells(), pixels.footprint()), (170, 511));
        assert!(d.warnings.iter().any(|w| w.contains("Pixels") && w.contains("512")), "{:?}", d.warnings);
    }

    /// The `description.xml` of a file of the samples, when it is there
    /// (the samples are not in the repository).
    fn sample(file: &str) -> Option<String> {
        use std::io::Read;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spikes/gdtf-import/samples").join(file);
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(std::fs::read(path).ok()?)).ok()?;
        let mut text = String::new();
        archive.by_name("description.xml").ok()?.read_to_string(&mut text).ok()?;
        Some(text)
    }

    /// Each mode's name, footprint and cells.
    fn modes(d: &Description) -> Vec<(&str, u16, u16)> {
        d.fixture_type.modes.iter().map(|m| (m.name.as_str(), m.footprint(), m.cells())).collect()
    }

    /// A real tube of the samples: one beam, three RGB modes.
    const TUBE: &str = "blenderdmx/BlenderDMX@AlpineTubeRGB@version5.gdtf";

    #[test]
    fn a_real_tube_s_modes_are_read_as_before() {
        let Some(xml) = sample(TUBE) else { return };
        let d = parse(&xml).unwrap();
        assert_eq!(modes(&d), [("RGB Simple", 3, 0), ("RGB Full", 6, 0), ("RGB Full Extra", 9, 0)]);
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    }

    #[test]
    fn a_real_tube_made_into_pixels_gives_its_cells() {
        let Some(xml) = sample(TUBE) else { return };
        // Ten pixels: a root whose references repeat the tube's beam, and
        // its first mode copied, its channels placed by the references.
        let references: String = (0..10)
            .map(|i| format!(r#"<GeometryReference Geometry="Beam 1" Name="Pixel {i}"><Break DMXBreak="1" DMXOffset="{}"/></GeometryReference>"#, 1 + i * 3))
            .collect();
        let start = xml.find(r#"<DMXMode Description="" Geometry="Beam 1" Name="RGB Simple">"#).unwrap();
        let end = start + xml[start..].find("</DMXMode>").unwrap() + "</DMXMode>".len();
        let mode = xml[start..end].replace(r#"Geometry="Beam 1" Name="RGB Simple""#, r#"Geometry="Tube" Name="Pixels""#).replace(r#"DMXBreak="1""#, r#"DMXBreak="Overwrite""#);
        let xml = xml
            .replace("</Geometries>", &format!(r#"<Geometry Name="Tube">{references}</Geometry></Geometries>"#))
            .replace("</DMXModes>", &format!("{mode}</DMXModes>"));
        let d = parse(&xml).unwrap();
        assert_eq!(modes(&d), [("RGB Simple", 3, 0), ("RGB Full", 6, 0), ("RGB Full Extra", 9, 0), ("Pixels", 30, 10)]);
        assert!(d.warnings.is_empty(), "{:?}", d.warnings);
        let pixels = &d.fixture_type.modes[3];
        let reds: Vec<u16> = pixels.channels.iter().filter(|c| c.attribute == Attribute::Red).map(|c| c.offset).collect();
        assert_eq!(reds, (0..10).map(|i| i * 3).collect::<Vec<_>>(), "in order along the tube");
    }

    #[test]
    fn overwrite_outside_any_reference_is_read_on_the_first_break() {
        let xml = r#"<GDTF><FixtureType Name="X"><DMXModes><DMXMode Name="M"><DMXChannels>
            <DMXChannel DMXBreak="Overwrite" Offset="1"><LogicalChannel Attribute="Dimmer"/></DMXChannel>
        </DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        let d = parse(xml).unwrap();
        assert_eq!(d.fixture_type.modes[0].footprint(), 1);
        assert!(d.warnings.iter().any(|w| w.contains("Overwrite")), "{:?}", d.warnings);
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
        assert!(matches!(result, Err(GdtfError::NoModes(reasons)) if reasons.len() == 1));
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
