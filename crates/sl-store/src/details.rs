//! What a GDTF file says beyond the channels (format 4): each channel's
//! functions and named ranges, and each type's wheels with their slots'
//! names, colours and pictures (PNG bytes, so a show stays complete on
//! another computer without the GDTF file). Built-in types and types saved
//! in formats 1 to 3 have none: they work as they always did.
//!
//! `write` runs inside `write.rs`'s transaction; `read` runs once the
//! types' modes and channels are read (`read.rs`), only for format 4 and
//! later, and checks everything: numbering without gaps, a function's
//! wheel among its type's, bounded counts and picture sizes.

use std::sync::Arc;

use rusqlite::{Connection, Transaction, params};
use sl_show::FixtureType;
use sl_show::functions::{Function, Functions, Image, NamedRange, Range, Slot, Span, Unit, Wheel};

use crate::StoreError;

/// The tables of format 4 (added to `write::SCHEMA`). Positions number
/// each list from 0 without gaps; DMX values are on the 16-bit scale; a
/// slot's colour is three bytes or NULL; `wheel` and `slot` count from 0.
pub const SCHEMA: &str = "
CREATE TABLE wheels (type_id INTEGER NOT NULL, position INTEGER NOT NULL, name TEXT NOT NULL,
    PRIMARY KEY (type_id, position));
CREATE TABLE wheel_slots (type_id INTEGER NOT NULL, wheel INTEGER NOT NULL, position INTEGER NOT NULL,
    name TEXT NOT NULL, red INTEGER, green INTEGER, blue INTEGER, image BLOB,
    PRIMARY KEY (type_id, wheel, position));
CREATE TABLE channel_functions (type_id INTEGER NOT NULL, mode INTEGER NOT NULL, channel INTEGER NOT NULL,
    position INTEGER NOT NULL, name TEXT NOT NULL, attribute TEXT NOT NULL, dmx_from INTEGER NOT NULL,
    dmx_to INTEGER NOT NULL, dmx_default INTEGER NOT NULL, physical_from REAL, physical_to REAL,
    unit TEXT NOT NULL, wheel INTEGER, depends_on TEXT,
    PRIMARY KEY (type_id, mode, channel, position));
CREATE TABLE channel_sets (type_id INTEGER NOT NULL, mode INTEGER NOT NULL, channel INTEGER NOT NULL,
    function INTEGER NOT NULL, position INTEGER NOT NULL, name TEXT NOT NULL, dmx_from INTEGER NOT NULL,
    dmx_to INTEGER NOT NULL, physical_from REAL, physical_to REAL, slot INTEGER,
    PRIMARY KEY (type_id, mode, channel, function, position));
";

/// Largest picture read back, in bytes (as `sl-gdtf` keeps them).
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
/// Most wheels, slots, functions and named ranges read back per list.
const MAX_WHEELS: usize = 32;
const MAX_SLOTS: usize = 256;
const MAX_FUNCTIONS: usize = 64;
const MAX_SETS: usize = 256;

/// A list position as stored.
fn to_sql(index: usize) -> Result<i64, StoreError> {
    i64::try_from(index).map_err(|_| StoreError::Invalid(format!("position {index} trop grande")))
}

/// A physical value as stored.
fn physical_columns(span: Option<Span>) -> (Option<f64>, Option<f64>) {
    span.map_or((None, None), |s| (Some(f64::from(s.from)), Some(f64::from(s.to))))
}

/// A text as it is stored: cut to what is read back (`MAX_TEXT`). A maker's
/// file may hold a name of any length; the show saved with it must open.
fn stored(text: &str) -> &str {
    let mut end = text.len().min(MAX_TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Writes the wheels and channel functions of one type.
pub fn write(tx: &Transaction<'_>, type_id: i64, fixture_type: &FixtureType) -> Result<(), StoreError> {
    for (position, wheel) in fixture_type.wheels.iter().enumerate() {
        let position = to_sql(position)?;
        tx.execute("INSERT INTO wheels (type_id, position, name) VALUES (?1, ?2, ?3)", params![type_id, position, stored(&wheel.name)])?;
        for (slot_position, slot) in wheel.slots.iter().enumerate() {
            let [red, green, blue] = slot.color.map_or([None; 3], |c| c.map(Some));
            tx.execute(
                "INSERT INTO wheel_slots (type_id, wheel, position, name, red, green, blue, image) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![type_id, position, to_sql(slot_position)?, stored(&slot.name), red, green, blue, slot.image.as_ref().map(|i| &i.0[..])],
            )?;
        }
    }
    for (mode_index, mode) in fixture_type.modes.iter().enumerate() {
        for (channel_index, channel) in mode.channels.iter().enumerate() {
            let at = (type_id, to_sql(mode_index)?, to_sql(channel_index)?);
            for (position, function) in channel.functions.all().iter().enumerate() {
                write_function(tx, at, to_sql(position)?, function)?;
            }
        }
    }
    Ok(())
}

/// One function and its named ranges; `at`: type, mode and channel.
fn write_function(tx: &Transaction<'_>, (type_id, mode, channel): (i64, i64, i64), position: i64, f: &Function) -> Result<(), StoreError> {
    let (physical_from, physical_to) = physical_columns(f.physical);
    tx.execute(
        "INSERT INTO channel_functions (type_id, mode, channel, position, name, attribute, dmx_from, dmx_to, dmx_default, physical_from, physical_to, unit, wheel, depends_on)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![type_id, mode, channel, position, stored(&f.name), stored(&f.attribute), f.range.from, f.range.to, f.default, physical_from, physical_to, f.unit.key(), f.wheel, f.depends_on.as_deref().map(stored)],
    )?;
    for (set_position, set) in f.sets.iter().enumerate() {
        let (physical_from, physical_to) = physical_columns(set.physical);
        tx.execute(
            "INSERT INTO channel_sets (type_id, mode, channel, function, position, name, dmx_from, dmx_to, physical_from, physical_to, slot)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![type_id, mode, channel, position, to_sql(set_position)?, stored(&set.name), set.range.from, set.range.to, physical_from, physical_to, set.slot],
        )?;
    }
    Ok(())
}

fn invalid(message: impl Into<String>) -> StoreError {
    StoreError::Invalid(message.into())
}

/// A stored position, checked to come next in a list of `len` items, at
/// most `max` long.
fn next_position(value: i64, len: usize, max: usize, what: &str) -> Result<(), StoreError> {
    match usize::try_from(value) {
        Ok(p) if p == len && p < max => Ok(()),
        _ => Err(invalid(format!("{what} mal numérotés ({value})"))),
    }
}

/// A stored index into a list.
fn index(value: i64) -> Result<usize, StoreError> {
    usize::try_from(value).map_err(|_| invalid(format!("position {value} impossible")))
}

/// A stored physical course: both ends or neither.
fn span(from: Option<f64>, to: Option<f64>) -> Result<Option<Span>, StoreError> {
    #[allow(clippy::cast_possible_truncation)] // written from an f32
    match (from, to) {
        (Some(a), Some(b)) => Span::new(a as f32, b as f32).map(Some).ok_or_else(|| invalid("valeur physique illisible")),
        (None, None) => Ok(None),
        _ => Err(invalid("valeur physique incomplète")),
    }
}

/// Reads the wheels and channel functions back into `types`, whose modes
/// and channels are already read.
pub fn read(db: &Connection, types: &mut [FixtureType]) -> Result<(), StoreError> {
    check_sizes(db)?;
    read_wheels(db, types)?;
    read_slots(db, types)?;
    let mut functions: Vec<Vec<Vec<Vec<Function>>>> = types.iter().map(|t| t.modes.iter().map(|m| vec![Vec::new(); m.channels.len()]).collect()).collect();
    read_functions(db, types, &mut functions)?;
    read_sets(db, types, &mut functions)?;
    for (fixture_type, modes) in types.iter_mut().zip(functions) {
        for (mode, channels) in fixture_type.modes.iter_mut().zip(modes) {
            for (channel, list) in mode.channels.iter_mut().zip(channels) {
                channel.functions = Functions::new(list);
            }
        }
    }
    Ok(())
}

/// Longest text read back (names, attributes), in bytes.
const MAX_TEXT: usize = 1024;
/// All the pictures of a show together, in bytes.
const MAX_IMAGES_TOTAL: usize = 256 * 1024 * 1024;

/// Refuses, before reading them, texts and pictures too long for any real
/// file (a file edited by hand or damaged): nothing huge is loaded.
fn check_sizes(db: &Connection) -> Result<(), StoreError> {
    let text = |column: &str| format!("length(CAST({column} AS BLOB)) > {MAX_TEXT}");
    let checks = [
        ("wheels", text("name")),
        ("wheel_slots", format!("{} OR length(image) > {MAX_IMAGE_BYTES}", text("name"))),
        ("channel_functions", ["name", "attribute", "unit", "depends_on"].map(text).join(" OR ")),
        ("channel_sets", text("name")),
    ];
    for (table, too_big) in checks {
        let found: bool = db.query_row(&format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE {too_big})"), [], |row| row.get(0))?;
        if found {
            return Err(invalid(format!("texte ou image trop long dans « {table} »")));
        }
    }
    let total: i64 = db.query_row("SELECT coalesce(sum(length(image)), 0) FROM wheel_slots", [], |row| row.get(0))?;
    if usize::try_from(total).map_or(true, |t| t > MAX_IMAGES_TOTAL) {
        return Err(invalid("images de roues trop grosses en tout"));
    }
    Ok(())
}

/// The wheels of each type, in order.
fn read_wheels(db: &Connection, types: &mut [FixtureType]) -> Result<(), StoreError> {
    let mut statement = db.prepare("SELECT type_id, position, name FROM wheels ORDER BY type_id, position")?;
    for row in statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))? {
        let (type_id, position, name) = row?;
        let fixture_type = types.get_mut(index(type_id)?).ok_or_else(|| invalid("roue d'un type inconnu"))?;
        next_position(position, fixture_type.wheels.len(), MAX_WHEELS, "roues")?;
        fixture_type.wheels.push(Wheel { name, slots: Vec::new() });
    }
    Ok(())
}

/// One stored slot row: type, wheel, position, name, colour, picture.
type SlotRow = (i64, i64, i64, String, [Option<u8>; 3], Option<Vec<u8>>);

/// The slots of each wheel, in order.
fn read_slots(db: &Connection, types: &mut [FixtureType]) -> Result<(), StoreError> {
    let mut statement = db.prepare("SELECT type_id, wheel, position, name, red, green, blue, image FROM wheel_slots ORDER BY type_id, wheel, position")?;
    let rows = statement.query_map([], |row| -> rusqlite::Result<SlotRow> {
        let color = [row.get::<_, Option<u8>>(4)?, row.get::<_, Option<u8>>(5)?, row.get::<_, Option<u8>>(6)?];
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, color, row.get(7)?))
    })?;
    for row in rows {
        let (type_id, wheel, position, name, color, image) = row?;
        let wheel = types.get_mut(index(type_id)?).and_then(|t| t.wheels.get_mut(index(wheel).ok()?)).ok_or_else(|| invalid("emplacement d'une roue inconnue"))?;
        next_position(position, wheel.slots.len(), MAX_SLOTS, "emplacements de roue")?;
        let color = match color {
            [Some(r), Some(g), Some(b)] => Some([r, g, b]),
            [None, None, None] => None,
            _ => return Err(invalid("couleur d'emplacement incomplète")),
        };
        if image.as_ref().is_some_and(|i| i.len() > MAX_IMAGE_BYTES) {
            return Err(invalid("image de roue trop grosse"));
        }
        wheel.slots.push(Slot { name, color, image: image.map(|bytes| Image(Arc::from(bytes))) });
    }
    Ok(())
}

/// One stored function row, its place first.
type FunctionRow = ((i64, i64, i64, i64), String, String, (u16, u16, u16), (Option<f64>, Option<f64>), String, Option<u16>, Option<String>);

/// The functions of each channel, in order, into `functions` (type, mode,
/// channel); a function's wheel must be one of its type's.
fn read_functions(db: &Connection, types: &[FixtureType], functions: &mut [Vec<Vec<Vec<Function>>>]) -> Result<(), StoreError> {
    let mut statement = db.prepare(
        "SELECT type_id, mode, channel, position, name, attribute, dmx_from, dmx_to, dmx_default, physical_from, physical_to, unit, wheel, depends_on
         FROM channel_functions ORDER BY type_id, mode, channel, position",
    )?;
    let rows = statement.query_map([], |row| -> rusqlite::Result<FunctionRow> {
        let place = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
        Ok((place, row.get(4)?, row.get(5)?, (row.get(6)?, row.get(7)?, row.get(8)?), (row.get(9)?, row.get(10)?), row.get(11)?, row.get(12)?, row.get(13)?))
    })?;
    for row in rows {
        let ((type_id, mode, channel, position), name, attribute, (from, to, default), (physical_from, physical_to), unit, wheel, depends_on) = row?;
        let type_index = index(type_id)?;
        let wheels = types.get(type_index).map_or(0, |t| t.wheels.len());
        if wheel.is_some_and(|w| usize::from(w) >= wheels) {
            return Err(invalid(format!("fonction « {name} » : roue inconnue")));
        }
        let list = functions.get_mut(type_index).and_then(|m| m.get_mut(index(mode).ok()?)).and_then(|c| c.get_mut(index(channel).ok()?)).ok_or_else(|| invalid("fonction d'un canal inconnu"))?;
        next_position(position, list.len(), MAX_FUNCTIONS, "fonctions de canal")?;
        let physical = span(physical_from, physical_to)?;
        list.push(Function { name, attribute, range: Range::new(from, to), default, physical, unit: Unit::from_key(&unit), wheel, depends_on, sets: Vec::new() });
    }
    Ok(())
}

/// One stored named range row, its place first.
type SetRow = ((i64, i64, i64, i64, i64), String, (u16, u16), (Option<f64>, Option<f64>), Option<u16>);

/// The named ranges of each function, in order.
fn read_sets(db: &Connection, types: &[FixtureType], functions: &mut [Vec<Vec<Vec<Function>>>]) -> Result<(), StoreError> {
    let mut statement = db.prepare(
        "SELECT type_id, mode, channel, function, position, name, dmx_from, dmx_to, physical_from, physical_to, slot
         FROM channel_sets ORDER BY type_id, mode, channel, function, position",
    )?;
    let rows = statement.query_map([], |row| -> rusqlite::Result<SetRow> {
        let place = (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?);
        Ok((place, row.get(5)?, (row.get(6)?, row.get(7)?), (row.get(8)?, row.get(9)?), row.get(10)?))
    })?;
    for row in rows {
        let ((type_id, mode, channel, function, position), name, (from, to), (physical_from, physical_to), slot) = row?;
        let type_index = index(type_id)?;
        let function = functions
            .get_mut(type_index)
            .and_then(|m| m.get_mut(index(mode).ok()?))
            .and_then(|c| c.get_mut(index(channel).ok()?))
            .and_then(|f| f.get_mut(index(function).ok()?))
            .ok_or_else(|| invalid("plage nommée d'une fonction inconnue"))?;
        next_position(position, function.sets.len(), MAX_SETS, "plages nommées")?;
        // A slot of the function's own wheel, one that wheel has.
        let slots = function.wheel.and_then(|w| types.get(type_index)?.wheels.get(usize::from(w))).map(|w| w.slots.len());
        if slot.is_some_and(|s| slots.is_none_or(|count| usize::from(s) >= count)) {
            return Err(invalid(format!("plage « {name} » : emplacement de roue inconnu")));
        }
        let physical = span(physical_from, physical_to)?;
        function.sets.push(NamedRange { name, range: Range::new(from, to), physical, slot });
    }
    Ok(())
}
