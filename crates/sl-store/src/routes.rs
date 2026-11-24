//! Where the universes go, as stored: one row per network destination in
//! `routes`, one row per USB destination in `usb_routes` (format 2 and
//! later), the network card in `meta`. Addresses are kept as text
//! ("2.0.0.10"); a USB box by its maker and product numbers and serial
//! number, never by its COM port.
//!
//! Called by `write.rs` inside the save's transaction and by `read.rs`
//! while a show is opened.

use std::net::Ipv4Addr;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::SacnUniverse;
use sl_engine::{BoxId, Family, Route, Target, UsbRoute};
use sl_show::OutputSettings;

use crate::{StoreError, USB_ROUTES_SINCE};

/// `kind` of an Art-Net row in `routes`; `number` is then its Port-Address.
const ART_NET: &str = "artnet";
/// `kind` of an sACN row in `routes`; `number` is then its sACN universe.
const SACN: &str = "sacn";

/// Writes the network card and every destination, in their list order.
/// `address` holds the Art-Net node, or the sACN receiver when unicast
/// (NULL for multicast).
pub fn write(tx: &Transaction<'_>, settings: &OutputSettings) -> Result<(), StoreError> {
    if let Some(card) = settings.interface {
        tx.execute("INSERT INTO meta (key, value) VALUES ('interface', ?1)", params![card.to_string()])?;
    }
    for (position, route) in settings.routes.iter().enumerate() {
        let (kind, address, number) = match route.target {
            Target::ArtNet { node, port } => (ART_NET, Some(node), port.value()),
            Target::Sacn { universe, unicast } => (SACN, unicast, universe.value()),
        };
        tx.execute(
            "INSERT INTO routes (position, universe, kind, address, number) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![position_to_sql(position)?, route.universe, kind, address.map(|a| a.to_string()), number],
        )?;
    }
    for (position, route) in settings.usb.iter().enumerate() {
        let device = &route.device;
        tx.execute(
            "INSERT INTO usb_routes (position, universe, vendor, product, serial, protocol, port) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![position_to_sql(position)?, route.universe, device.vendor, device.product, device.serial, route.family.key(), route.port],
        )?;
    }
    Ok(())
}

fn position_to_sql(position: usize) -> Result<i64, StoreError> {
    i64::try_from(position).map_err(|_| StoreError::Invalid("trop de destinations".to_owned()))
}

/// Reads the destinations of a show in format `version`, refusing any the
/// engine could not send (same rule as when they are set by hand).
pub fn read(db: &Connection, version: i64) -> Result<OutputSettings, StoreError> {
    let interface = db
        .query_row("SELECT value FROM meta WHERE key = 'interface'", [], |row| row.get::<_, String>(0))
        .optional()?
        .map(|text| ip(&text))
        .transpose()?;
    let routes = read_network(db)?;
    // Format 1 shows were saved before USB boxes were driven.
    let usb = if version >= USB_ROUTES_SINCE { read_usb(db)? } else { Vec::new() };
    let settings = OutputSettings { interface, routes, usb };
    settings.check().map_err(|e| invalid(&e))?;
    Ok(settings)
}

/// The network destinations in their stored order. An Art-Net row needs
/// its node's address; universe 0 and out-of-range numbers are refused.
fn read_network(db: &Connection) -> Result<Vec<Route>, StoreError> {
    let mut routes = Vec::new();
    let mut statement = db.prepare("SELECT universe, kind, address, number FROM routes ORDER BY position")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, u16>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?, row.get::<_, u16>(3)?)))?;
    for row in rows {
        let (universe, kind, address, number) = row?;
        let address = address.as_deref().map(ip).transpose()?;
        let target = match (kind.as_str(), address) {
            (ART_NET, Some(node)) => Target::ArtNet { node, port: PortAddress::new(number).map_err(|e| invalid(&e))? },
            (SACN, unicast) => Target::Sacn { universe: SacnUniverse::new(number).map_err(|e| invalid(&e))?, unicast },
            _ => return Err(StoreError::Invalid(format!("destination inconnue « {kind} »"))),
        };
        if universe == 0 {
            return Err(StoreError::Invalid("destination de l'univers 0".to_owned()));
        }
        routes.push(Route { universe, target });
    }
    Ok(routes)
}

/// The USB destinations in their stored order; an unknown protocol is
/// refused (universe and output are checked by the caller).
fn read_usb(db: &Connection) -> Result<Vec<UsbRoute>, StoreError> {
    let mut statement = db.prepare("SELECT universe, vendor, product, serial, protocol, port FROM usb_routes ORDER BY position")?;
    let rows = statement.query_map([], |row| {
        let device = BoxId { vendor: row.get(1)?, product: row.get(2)?, serial: row.get(3)? };
        Ok((row.get::<_, u16>(0)?, device, row.get::<_, String>(4)?, row.get::<_, u8>(5)?))
    })?;
    let mut routes = Vec::new();
    for row in rows {
        let (universe, device, protocol, port) = row?;
        let family = Family::from_key(&protocol).ok_or_else(|| StoreError::Invalid(format!("protocole de boîtier USB inconnu « {protocol} »")))?;
        routes.push(UsbRoute { universe, device, family, port });
    }
    Ok(routes)
}

fn ip(text: &str) -> Result<Ipv4Addr, StoreError> {
    text.parse().map_err(|_| StoreError::Invalid(format!("adresse IP illisible « {text} »")))
}

fn invalid(e: &dyn std::fmt::Display) -> StoreError {
    StoreError::Invalid(e.to_string())
}
