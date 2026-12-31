//! Reading a show back, refusing anything that does not hold together:
//! the same patch rules as when patching by hand, no gaps in the numbering
//! that fixtures rely on, no channel of a mode on top of another.
//!
//! Called by `load` (`lib.rs`); the file is opened read-only and read in
//! full before anything is returned.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{Connection, Error, ErrorCode, OpenFlags, OptionalExtension};
use sl_show::fixture_type::{Channel, Home, MAX_CELLS, Mode, Resolution};
use sl_show::{Address, Fixture, FixtureId, FixtureType, Patch, Position, ShowData, Values};

use crate::names::parse_attribute;
use crate::{APPLICATION_ID, CELLS_SINCE, DETAILS_SINCE, FINE_SLOTS_SINCE, SCHEMA_VERSION, ShowFile, StoreError};

/// Opens a show file.
pub fn load(path: &Path) -> Result<ShowFile, StoreError> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(not_a_show)?;
    let application: i32 = db.pragma_query_value(None, "application_id", |row| row.get(0)).map_err(not_a_show)?;
    if application != APPLICATION_ID {
        return Err(StoreError::NotAShow);
    }
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        return Err(StoreError::Invalid(format!("numéro de format impossible ({version})")));
    }
    if version > SCHEMA_VERSION {
        return Err(StoreError::TooNew(version));
    }
    read_show(&db, version).map_err(|e| match e {
        StoreError::Sqlite(e) => damaged(e),
        other => other,
    })
}

/// Before the file is known to be a show: something that is not a
/// database at all is simply not a show.
fn not_a_show(e: Error) -> StoreError {
    match &e {
        Error::SqliteFailure(f, _) if f.code == ErrorCode::NotADatabase => StoreError::NotAShow,
        _ => StoreError::Sqlite(e),
    }
}

/// Once it is known to be a show: missing tables, damaged pages or values
/// of the wrong kind mean a damaged show. Disk and lock errors stay what
/// they are.
fn damaged(e: Error) -> StoreError {
    let content = match &e {
        Error::SqliteFailure(f, _) => matches!(f.code, ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase | ErrorCode::TypeMismatch | ErrorCode::Unknown),
        Error::FromSqlConversionFailure(..) | Error::InvalidColumnType(..) | Error::IntegralValueOutOfRange(..) => true,
        _ => false,
    };
    if content { StoreError::Invalid(format!("contenu illisible ({e})")) } else { StoreError::Sqlite(e) }
}

/// A stored list position; a negative or absurd one means a damaged file.
fn from_sql(value: i64) -> Result<usize, StoreError> {
    usize::try_from(value).map_err(|_| StoreError::Invalid(format!("position {value} impossible")))
}

fn invalid(message: impl Into<String>) -> StoreError {
    StoreError::Invalid(message.into())
}

/// Reads a show written in format `version` (already checked to be one
/// this softlight knows).
fn read_show(db: &Connection, version: i64) -> Result<ShowFile, StoreError> {
    let master = read_master(db)?;
    // Before format 3, every channel and value is the whole fixture's.
    let cells = version >= CELLS_SINCE;
    let mut types = read_types(db, version)?;
    // Before format 4, no type has its functions and wheels.
    if version >= DETAILS_SINCE {
        crate::details::read(db, &mut types)?;
    }
    let patch = read_fixtures(db, types)?;
    let values = read_values(db, &patch, cells)?;
    let outputs = crate::routes::read(db, version)?;
    let mut statement = db.prepare("SELECT name, content FROM parts")?;
    let parts = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?.collect::<Result<_, _>>()?;
    Ok(ShowFile { data: ShowData { patch, values, master, outputs }, parts })
}

/// The master level from `meta`, brought into 0..=1; missing or not a
/// number means a damaged show.
fn read_master(db: &Connection) -> Result<f32, StoreError> {
    let text = db.query_row("SELECT value FROM meta WHERE key = 'master'", [], |row| row.get::<_, String>(0)).optional()?.ok_or_else(|| invalid("niveau général absent"))?;
    match text.parse::<f32>() {
        Ok(level) if level.is_finite() => Ok(level.clamp(0.0, 1.0)),
        _ => Err(invalid(format!("niveau général illisible « {text} »"))),
    }
}

/// Fixture types with their modes and channels (with their cells when
/// format `version` has them), each mode checked by the rule `Mode::check`.
fn read_types(db: &Connection, version: i64) -> Result<Vec<FixtureType>, StoreError> {
    let mut types = Vec::new();
    let mut statement = db.prepare("SELECT id, manufacturer, name FROM fixture_types ORDER BY id")?;
    for row in statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))? {
        let (id, manufacturer, name) = row?;
        // Fixtures point at types by position: numbering must have no gap.
        if from_sql(id)? != types.len() {
            return Err(invalid(format!("types de projecteurs mal numérotés ({id})")));
        }
        types.push(FixtureType { manufacturer, name, modes: Vec::new(), wheels: Vec::new() });
    }
    let mut statement = db.prepare("SELECT type_id, position, name FROM modes ORDER BY type_id, position")?;
    for row in statement.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?)))? {
        let (type_id, position, name) = row?;
        let fixture_type = types.get_mut(from_sql(type_id)?).ok_or_else(|| invalid(format!("mode d'un type inconnu ({type_id})")))?;
        if from_sql(position)? != fixture_type.modes.len() {
            return Err(invalid(format!("modes mal numérotés pour « {} »", fixture_type.name)));
        }
        fixture_type.modes.push(Mode { name, channels: Vec::new() });
    }
    read_channels(db, &mut types, version)?;
    for mode in types.iter().flat_map(|t| &t.modes) {
        check_mode(mode)?;
    }
    Ok(types)
}

/// The `cell` column where the format has one (`cells`), else 0 for every
/// row: the whole fixture.
const fn cell_column(cells: bool) -> &'static str {
    if cells { "cell" } else { "0" }
}

/// Fills the modes of `types` with their channels, in stored order; a
/// channel of an unknown mode, or a gap in the numbering, is refused.
fn read_channels(db: &Connection, types: &mut [FixtureType], version: i64) -> Result<(), StoreError> {
    let query = format!("SELECT type_id, mode, position, attribute, offset, fine, home, {}, {} FROM channels ORDER BY type_id, mode, position", cell_column(version >= CELLS_SINCE), if version >= FINE_SLOTS_SINCE { "fine_slot" } else { "NULL" });
    let mut statement = db.prepare(&query)?;
    let rows = statement.query_map([], |row| {
        let stored = (row.get::<_, u16>(4)?, row.get::<_, bool>(5)?, row.get::<_, u16>(6)?, row.get::<_, u16>(7)?, row.get::<_, Option<u16>>(8)?);
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, i64>(2)?, row.get::<_, String>(3)?, stored))
    })?;
    for row in rows {
        let (type_id, mode, position, attribute, (offset, fine, home, cell, fine_slot)) = row?;
        let (type_id, mode) = (from_sql(type_id)?, from_sql(mode)?);
        let mode = types.get_mut(type_id).and_then(|t| t.modes.get_mut(mode)).ok_or_else(|| invalid("canal d'un mode inconnu"))?;
        if from_sql(position)? != mode.channels.len() {
            return Err(invalid(format!("canaux mal numérotés dans le mode « {} »", mode.name)));
        }
        let resolution = match (fine, fine_slot) {
            (false, None) => Resolution::Coarse,
            (true, None) => Resolution::Fine,
            (true, Some(slot)) => Resolution::Split(slot),
            (false, Some(_)) => return Err(invalid(format!("canal fin sans canal principal dans le mode « {} »", mode.name))),
        };
        mode.channels.push(Channel::plain(parse_attribute(&attribute), offset, resolution, Home::exact(home), cell));
    }
    Ok(())
}

/// A mode fits in a universe and no two of its channels share a DMX slot:
/// the same rule (`Mode::check`) as when a type is added to the show.
fn check_mode(mode: &Mode) -> Result<(), StoreError> {
    mode.check().map_err(|why| invalid(format!("mode « {} » : {why}", mode.name)))
}

/// The fixtures in their stored order, each checked against those read
/// before it (numbers, address, overlaps, position).
fn read_fixtures(db: &Connection, types: Vec<FixtureType>) -> Result<Patch, StoreError> {
    let mut patch = Patch { types, fixtures: Vec::new() };
    let mut ids = HashSet::new();
    let mut statement = db.prepare("SELECT id, name, type_id, mode, universe, channel, x, y FROM fixtures ORDER BY position")?;
    let rows = statement.query_map([], |row| {
        let address = (row.get::<_, Option<u16>>(4)?, row.get::<_, Option<u16>>(5)?);
        let place = (row.get::<_, f64>(6)?, row.get::<_, f64>(7)?);
        Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?, row.get::<_, i64>(2)?, row.get::<_, i64>(3)?, address, place))
    })?;
    for row in rows {
        let (id, name, fixture_type, mode, address, (x, y)) = row?;
        let address = match address {
            (Some(universe), Some(channel)) => Some(Address { universe, channel }),
            (None, None) => None,
            _ => return Err(invalid(format!("adresse incomplète pour le projecteur {id}"))),
        };
        let position = Position { x: to_f32(x), y: to_f32(y) };
        if position.finite() != position {
            return Err(invalid(format!("position illisible pour le projecteur {id}")));
        }
        let fixture = Fixture { id: FixtureId(id), name, fixture_type: from_sql(fixture_type)?, mode: from_sql(mode)?, address, position };
        if !ids.insert(fixture.id) {
            return Err(invalid(format!("le numéro {id} apparaît deux fois")));
        }
        // The same rules as when patching by hand.
        patch.check(&fixture).map_err(|e| invalid(e.to_string()))?;
        patch.fixtures.push(fixture);
    }
    Ok(patch)
}

/// The values set on fixtures (with their cells when the format has
/// them); a value of a fixture not in the patch, or of a cell no mode can
/// have, is refused.
fn read_values(db: &Connection, patch: &Patch, cells: bool) -> Result<Values, StoreError> {
    let mut values = Values::default();
    let query = format!("SELECT fixture_id, {}, attribute, value FROM fixture_values", cell_column(cells));
    let mut statement = db.prepare(&query)?;
    for row in statement.query_map([], |row| Ok((FixtureId(row.get(0)?), row.get::<_, u16>(1)?, row.get::<_, String>(2)?, row.get::<_, f64>(3)?)))? {
        let (fixture, cell, attribute, value) = row?;
        if patch.fixture(fixture).is_none() {
            return Err(invalid(format!("valeur d'un projecteur absent ({})", fixture.0)));
        }
        if cell > MAX_CELLS {
            return Err(invalid(format!("valeur du pixel {cell} du projecteur {} ({MAX_CELLS} au plus)", fixture.0)));
        }
        values.set_cell(fixture, cell, parse_attribute(&attribute), Some(to_f32(value)));
    }
    Ok(values)
}

/// A stored value back to `f32`; `Values::set` then keeps it in 0..=1.
fn to_f32(value: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // written from an f32, so exact
    let narrowed = value as f32;
    narrowed
}
