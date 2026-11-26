//! Test-evening tool: checks real DMX hardware without the interface.
//!
//! ```text
//! sl-test decouvrir                      find Art-Net nodes on the network
//! sl-test canal --vers 2.0.0.10 --canal 1 --valeur 255
//! sl-test chenillard --vers diffusion --debut 1 --nombre 8
//! sl-test canal --sacn --univers 1 --canal 1 --valeur 255
//! sl-test usb                            list the USB DMX boxes plugged in
//! sl-test usb-chenillard --boitier 1 --debut 1 --nombre 8
//! sl-test usb-sonde --vid 0962 --pid 1000 --fichier sonde.txt
//!                                        describe a USB device, sending nothing
//! sl-test lire-gdtf fichier.gdtf         show what softlight reads from a GDTF file
//! ```
//!
//! Every command that lights something goes through the real output
//! engine (`sl-engine`), at its real rate, and the tool prints the
//! engine's counters at the end. Each command runs on the main thread
//! until it is done (or Ctrl+C), next to the engine's own threads.

// This program's job is to print to the terminal.
#![allow(clippy::print_stdout)]

mod discover;
mod probe;
mod usb;

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand};
use sl_dmx::artnet::PortAddress;
use sl_dmx::sacn::{SacnSource, SacnUniverse};
use sl_engine::{DEFAULT_RATE_HZ, Frames, Output, Route, Target, UniverseFrame};

/// softlight's universe number used by the tool.
const UNIVERSE: u16 = 1;
/// Time each channel of the chase stays on.
pub(crate) const CHASE_STEP: Duration = Duration::from_millis(250);

// clap turns the `///` texts of the command line's types below into what
// `--help` prints (in French), so notes for readers are `//` comments.
// Options without help: `canal` (1..=512), `valeur` (level, 0..=255),
// `secondes` (how long to send), `debut` and `nombre` (the chase's first
// channel and how many channels).
#[derive(Debug, Parser)]
#[command(name = "sl-test", about = "Teste du vrai matériel DMX avec le moteur de softlight")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Trouve les nodes Art-Net du réseau (ArtPoll).
    Decouvrir {
        /// Durée d'écoute des réponses.
        #[arg(long, default_value_t = 3)]
        secondes: u64,
        /// Adresse IP de la carte réseau à utiliser (par défaut : celle du système).
        #[arg(long)]
        interface: Option<Ipv4Addr>,
    },
    /// Lit un fichier GDTF et montre ses modes et canaux, comme softlight les comprend.
    LireGdtf {
        /// Chemin du fichier .gdtf.
        fichier: std::path::PathBuf,
    },
    /// Allume un canal à une valeur.
    Canal {
        #[command(flatten)]
        sortie: Sortie,
        #[arg(long)]
        canal: u16,
        #[arg(long, default_value_t = 255)]
        valeur: u8,
        #[arg(long, default_value_t = 10)]
        secondes: u64,
    },
    /// Allume des canaux l'un après l'autre (4 par seconde).
    Chenillard {
        #[command(flatten)]
        sortie: Sortie,
        #[arg(long, default_value_t = 1)]
        debut: u16,
        #[arg(long, default_value_t = 8)]
        nombre: u16,
        #[arg(long, default_value_t = 30)]
        secondes: u64,
    },
    /// Liste les boîtiers DMX USB branchés, numérotés, avec ce qu'il faut faire pour chacun.
    Usb,
    /// Chenillard sur un boîtier USB (son numéro dans « sl-test usb »), sur sa première sortie.
    UsbChenillard {
        /// Numéro du boîtier, comme « sl-test usb » le donne.
        #[arg(long, default_value_t = 1)]
        boitier: usize,
        /// Pour un adaptateur FTDI qui ne dit pas ce qu'il est : open-dmx ou pro (Eurolite PRO MK2).
        #[arg(long)]
        protocole: Option<String>,
        #[arg(long, default_value_t = 1)]
        debut: u16,
        #[arg(long, default_value_t = 8)]
        nombre: u16,
        #[arg(long, default_value_t = 30)]
        secondes: u64,
    },
    /// Décrit un appareil USB sans rien lui envoyer : descripteurs, chaînes, pilote, ouverture possible.
    UsbSonde {
        /// Numéro du boîtier, comme « sl-test usb » le donne.
        #[arg(long)]
        boitier: Option<usize>,
        /// Numéro USB du fabricant, en hexadécimal (0962), même pour un appareil non reconnu.
        #[arg(long, value_parser = probe::parse_hex)]
        vid: Option<u16>,
        /// Numéro USB du produit, en hexadécimal (1000).
        #[arg(long, value_parser = probe::parse_hex)]
        pid: Option<u16>,
        /// Demande aussi à la puce si c'est un Cypress EZ-USB (une lecture d'un octet, aucune écriture).
        #[arg(long)]
        ezusb: bool,
        /// Écrit aussi le rapport dans ce fichier.
        #[arg(long)]
        fichier: Option<std::path::PathBuf>,
    },
}

/// Where to send.
#[derive(Debug, clap::Args)]
struct Sortie {
    /// Adresse IP du node Art-Net, ou « diffusion » pour tout le réseau.
    #[arg(long, default_value = "diffusion")]
    vers: String,
    /// Envoyer en sACN (multicast) au lieu d'Art-Net.
    #[arg(long)]
    sacn: bool,
    /// Univers : Port-Address Art-Net (0 et plus) ou univers sACN (1 et plus).
    #[arg(long)]
    univers: Option<u16>,
    /// Adresse IP de la carte réseau reliée au node (utile avec le Wi-Fi ou un VPN).
    #[arg(long)]
    interface: Option<Ipv4Addr>,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Decouvrir { secondes, interface } => discover::run(Duration::from_secs(secondes), interface),
        Command::LireGdtf { fichier } => show_gdtf(&fichier),
        Command::Canal { sortie, canal, valeur, secondes } => check_channels(canal, 1).and_then(|()| run_output(&sortie, Duration::from_secs(secondes), |_| vec![(canal, valeur)])),
        Command::Chenillard { sortie, debut, nombre, secondes } => check_channels(debut, nombre).and_then(|()| run_output(&sortie, Duration::from_secs(secondes), |elapsed| {
            let step = u16::try_from(elapsed.as_millis() / CHASE_STEP.as_millis()).unwrap_or(0) % nombre.max(1);
            vec![(debut.saturating_add(step), 255)]
        })),
        Command::Usb => usb::list(),
        Command::UsbChenillard { boitier, protocole, debut, nombre, secondes } => {
            check_channels(debut, nombre).and_then(|()| usb::chase(boitier, protocole.as_deref(), (debut, nombre), Duration::from_secs(secondes), &stop_on_ctrl_c()))
        }
        Command::UsbSonde { boitier, vid, pid, ezusb, fichier } => probe::run(boitier, (vid, pid), ezusb, fichier.as_deref()),
    };
    if let Err(e) = result {
        println!("Erreur : {e}");
        std::process::exit(1);
    }
}

/// Prints what softlight reads from a GDTF file.
fn show_gdtf(path: &std::path::Path) -> Result<(), String> {
    let d = sl_gdtf::read_file(path).map_err(|e| e.to_string())?;
    println!("{} — {}", d.fixture_type.manufacturer, d.fixture_type.name);
    for mode in &d.fixture_type.modes {
        println!("  Mode « {} » : {} canaux", mode.name, mode.footprint());
        for channel in &mode.channels {
            let bits = if channel.resolution == sl_show::Resolution::Fine { "16 bits" } else { "8 bits" };
            println!("    {:>3}  {:<16} {bits}, repos {:.0} %", channel.offset + 1, format!("{:?}", channel.attribute), channel.home.unit() * 100.0);
        }
    }
    for warning in &d.warnings {
        println!("  ⚠ {warning}");
    }
    Ok(())
}

/// Refuses channels outside 1..=512 before anything is sent.
fn check_channels(first: u16, count: u16) -> Result<(), String> {
    let last = u32::from(first) + u32::from(count.max(1)) - 1;
    if first == 0 || last > u32::from(sl_dmx::DMX_SLOT_COUNT) {
        return Err(format!("les canaux {first} à {last} sortent de l'univers (1 à 512)"));
    }
    Ok(())
}

/// The output, sent back to dark when it ends, whatever the reason
/// (end, error, Ctrl+C): a node keeps the last look it received.
struct DarkOnExit(Output);

impl Drop for DarkOnExit {
    fn drop(&mut self) {
        self.0.set_frames(Frames { universes: vec![UniverseFrame::new(UNIVERSE)] });
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// Sends, for `duration`, the channels `levels(elapsed)` returns.
fn run_output(sortie: &Sortie, duration: Duration, levels: impl Fn(Duration) -> Vec<(u16, u8)>) -> Result<(), String> {
    let route = Route { universe: UNIVERSE, target: target(sortie)? };
    let source = SacnSource::new(random_id(), "softlight sl-test", 100).map_err(|e| e.to_string())?;
    let output = DarkOnExit(Output::start(DEFAULT_RATE_HZ, source, sortie.interface).map_err(|e| format!("réseau : {e}"))?);
    let stop = stop_on_ctrl_c();
    output.0.set_routes(vec![route]);
    let card = sortie.interface.map_or_else(|| "carte choisie par le système".to_owned(), |ip| format!("carte {ip}"));
    println!("Envoi vers {} ({card}) pendant {} s… (Ctrl+C pour arrêter)", route.target.socket_address(), duration.as_secs());
    let start = Instant::now();
    while start.elapsed() < duration && !stop.load(Ordering::Acquire) {
        let mut universe = UniverseFrame::new(UNIVERSE);
        for (channel, value) in levels(start.elapsed()) {
            universe.levels.set(channel, value).map_err(|e| e.to_string())?;
        }
        output.0.set_frames(Frames { universes: vec![universe] });
        std::thread::sleep(Duration::from_millis(20));
    }
    let stats = output.0.stats();
    println!(
        "Terminé : {} images, {} paquets, {} erreurs d'envoi, {} images en retard, {} sautées.",
        stats.frames, stats.packets, stats.send_errors, stats.late_frames, stats.skipped_frames
    );
    Ok(())
}

/// A switch Ctrl+C turns on, so a run ends cleanly (light cut) instead of
/// being killed mid-frame.
fn stop_on_ctrl_c() -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    if let Err(e) = ctrlc::set_handler(move || flag.store(true, Ordering::Release)) {
        println!("Ctrl+C ne pourra pas arrêter proprement ({e}) : attends la fin.");
    }
    stop
}

/// Where `--vers`, `--sacn` and `--univers` say to send: sACN multicast
/// (universe 1 by default), or Art-Net to a node or broadcast
/// (Port-Address 0 by default).
fn target(sortie: &Sortie) -> Result<Target, String> {
    if sortie.sacn {
        let universe = SacnUniverse::new(sortie.univers.unwrap_or(1)).map_err(|e| e.to_string())?;
        return Ok(Target::Sacn { universe, unicast: None });
    }
    let node = if sortie.vers == "diffusion" {
        // Through the chosen card's own broadcast address when there is one:
        // macOS can send 255.255.255.255 through the Wi-Fi instead.
        sortie.interface.and_then(card_broadcast).unwrap_or(Ipv4Addr::BROADCAST)
    } else {
        sortie.vers.parse().map_err(|_| format!("« {} » n'est pas une adresse IP", sortie.vers))?
    };
    let port = PortAddress::new(sortie.univers.unwrap_or(0)).map_err(|e| e.to_string())?;
    Ok(Target::ArtNet { node, port })
}

/// The broadcast address of the card with address `ip` (2.255.255.255 for
/// 2.0.0.1/8), as the system reports it.
fn card_broadcast(ip: Ipv4Addr) -> Option<Ipv4Addr> {
    if_addrs::get_if_addrs().ok()?.into_iter().find_map(|i| match i.addr {
        if_addrs::IfAddr::V4(v4) if v4.ip == ip => v4.broadcast,
        _ => None,
    })
}

/// A source id different at each run (sACN asks for one per sender).
fn random_id() -> [u8; 16] {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut id = [0u8; 16];
    id.copy_from_slice(&nanos.to_le_bytes());
    id
}
