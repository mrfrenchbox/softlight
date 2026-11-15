//! Where the universes go, as stored: one row per destination, the
//! network card in `meta`. Addresses are kept as text ("2.0.0.10").

use std::net::Ipv4Addr;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::SacnUniverse;
use sl_engine::{Route, Target};
use sl_show::OutputSettings;

use crate::StoreError;

const ART_NET: &str = "artnet";
const SACN: &str = "sacn";

pub fn write(tx: &Transaction<'_>, settings: &OutputSettings) -> Result<(), StoreError> {
    if let Some(card) = settings.interface {
        tx.execute("INSERT INTO meta (key, value) VALUES ('interface', ?1)", params![card.to_string()])?;
    }
    for (position, route) in settings.routes.iter().enumerate() {
        let (kind, address, number) = match route.target {
            Target::ArtNet { node, port } => (ART_NET, Some(node), port.value()),
            Target::Sacn { universe, unicast } => (SACN, unicast, universe.value()),
        };
        let position = i64::try_from(position).map_err(|_| StoreError::Invalid("trop de destinations".to_owned()))?;
        tx.execute(
            "INSERT INTO routes (position, universe, kind, address, number) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![position, route.universe, kind, address.map(|a| a.to_string()), number],
        )?;
    }
    Ok(())
}

pub fn read(db: &Connection) -> Result<OutputSettings, StoreError> {
    let interface = db
        .query_row("SELECT value FROM meta WHERE key = 'interface'", [], |row| row.get::<_, String>(0))
        .optional()?
        .map(|text| ip(&text))
        .transpose()?;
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
    if routes.len() > sl_engine::output::MAX_ROUTES {
        return Err(StoreError::Invalid(format!("{} destinations, trop pour le moteur", routes.len())));
    }
    Ok(OutputSettings { interface, routes })
}

fn ip(text: &str) -> Result<Ipv4Addr, StoreError> {
    text.parse().map_err(|_| StoreError::Invalid(format!("adresse IP illisible « {text} »")))
}

fn invalid(e: &dyn std::fmt::Display) -> StoreError {
    StoreError::Invalid(e.to_string())
}
