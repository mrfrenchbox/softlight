//! Writing a show into a fresh database: schema, format marks and content
//! in one transaction.
//!
//! Called by `save` (`lib.rs`) on the empty temporary database that
//! `file.rs` then puts in place of the show.

use rusqlite::{Connection, Transaction, params};
use sl_show::fixture_type::Resolution;

use crate::names::attribute_name;
use sl_show::ShowData;

use crate::{APPLICATION_ID, SCHEMA_VERSION, ShowFile, StoreError};

/// The tables of format `SCHEMA_VERSION`. A type's `id` and a mode's
/// `position` are their indexes in their lists, which fixtures refer to
/// (`type_id`, `mode`); other `position` columns keep list orders. `fine`
/// is 0 or 1 (`fine_slot`: where the fine byte sits when it does not follow
/// the coarse one), `home` a resting value on 0..=65535, `cell` 0 for the whole
/// fixture or a pixel's number; `meta` holds the master level and the
/// network card.
pub const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE fixture_types (id INTEGER PRIMARY KEY, manufacturer TEXT NOT NULL, name TEXT NOT NULL);
CREATE TABLE modes (type_id INTEGER NOT NULL, position INTEGER NOT NULL, name TEXT NOT NULL, PRIMARY KEY (type_id, position));
CREATE TABLE channels (type_id INTEGER NOT NULL, mode INTEGER NOT NULL, position INTEGER NOT NULL,
    attribute TEXT NOT NULL, offset INTEGER NOT NULL, fine INTEGER NOT NULL, home INTEGER NOT NULL,
    cell INTEGER NOT NULL, fine_slot INTEGER, PRIMARY KEY (type_id, mode, position));
CREATE TABLE fixtures (id INTEGER PRIMARY KEY, position INTEGER NOT NULL UNIQUE, name TEXT NOT NULL,
    type_id INTEGER NOT NULL, mode INTEGER NOT NULL, universe INTEGER, channel INTEGER,
    x REAL NOT NULL, y REAL NOT NULL);
CREATE TABLE fixture_values (fixture_id INTEGER NOT NULL, cell INTEGER NOT NULL, attribute TEXT NOT NULL,
    value REAL NOT NULL, PRIMARY KEY (fixture_id, cell, attribute));
CREATE TABLE routes (position INTEGER PRIMARY KEY, universe INTEGER NOT NULL, kind TEXT NOT NULL,
    address TEXT, number INTEGER NOT NULL);
CREATE TABLE usb_routes (position INTEGER PRIMARY KEY, universe INTEGER NOT NULL, vendor INTEGER NOT NULL,
    product INTEGER NOT NULL, serial TEXT NOT NULL, protocol TEXT NOT NULL, port INTEGER NOT NULL);
CREATE TABLE parts (name TEXT PRIMARY KEY, content TEXT NOT NULL);
";

/// Writes the whole show into an empty database.
pub fn write(db: &mut Connection, file: &ShowFile) -> Result<(), StoreError> {
    let show = &file.data;
    let tx = db.transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.execute_batch(crate::details::SCHEMA)?;
    tx.pragma_update(None, "application_id", APPLICATION_ID)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.execute("INSERT INTO meta (key, value) VALUES ('master', ?1)", params![show.master.to_string()])?;
    write_types(&tx, show)?;
    write_fixtures(&tx, show)?;
    crate::routes::write(&tx, &show.outputs)?;
    for (name, content) in &file.parts {
        tx.execute("INSERT INTO parts (name, content) VALUES (?1, ?2)", params![name, content])?;
    }
    tx.commit()?;
    Ok(())
}

/// A list position as stored (SQLite integers are `i64`).
fn to_sql(index: usize) -> Result<i64, StoreError> {
    i64::try_from(index).map_err(|_| StoreError::Invalid(format!("position {index} trop grande")))
}

/// Every fixture type with its modes and channels, numbered by their
/// place in their lists.
fn write_types(tx: &Transaction<'_>, show: &ShowData) -> Result<(), StoreError> {
    for (type_id, fixture_type) in show.patch.types.iter().enumerate() {
        let type_id = to_sql(type_id)?;
        tx.execute("INSERT INTO fixture_types (id, manufacturer, name) VALUES (?1, ?2, ?3)", params![type_id, fixture_type.manufacturer, fixture_type.name])?;
        for (mode_index, mode) in fixture_type.modes.iter().enumerate() {
            let mode_index = to_sql(mode_index)?;
            tx.execute("INSERT INTO modes (type_id, position, name) VALUES (?1, ?2, ?3)", params![type_id, mode_index, mode.name])?;
            for (position, channel) in mode.channels.iter().enumerate() {
                let (fine, fine_slot) = match channel.resolution {
                    Resolution::Coarse => (false, None),
                    Resolution::Fine => (true, None),
                    Resolution::Split(slot) => (true, Some(slot)),
                };
                tx.execute(
                    "INSERT INTO channels (type_id, mode, position, attribute, offset, fine, home, cell, fine_slot) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![type_id, mode_index, to_sql(position)?, attribute_name(&channel.attribute), channel.offset, fine, channel.home.raw(), channel.cell, fine_slot],
                )?;
            }
        }
        crate::details::write(tx, type_id, fixture_type)?;
    }
    Ok(())
}

/// Every fixture, in list order, with the values set on it.
fn write_fixtures(tx: &Transaction<'_>, show: &ShowData) -> Result<(), StoreError> {
    for (position, fixture) in show.patch.fixtures.iter().enumerate() {
        tx.execute(
            "INSERT INTO fixtures (id, position, name, type_id, mode, universe, channel, x, y) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                fixture.id.0,
                to_sql(position)?,
                fixture.name,
                to_sql(fixture.fixture_type)?,
                to_sql(fixture.mode)?,
                fixture.address.map(|a| a.universe),
                fixture.address.map(|a| a.channel),
                f64::from(fixture.position.x),
                f64::from(fixture.position.y)
            ],
        )?;
        for (cell, attribute, value) in show.values.of(fixture.id) {
            tx.execute(
                "INSERT INTO fixture_values (fixture_id, cell, attribute, value) VALUES (?1, ?2, ?3, ?4)",
                params![fixture.id.0, cell, attribute_name(&attribute), f64::from(value)],
            )?;
        }
    }
    Ok(())
}
