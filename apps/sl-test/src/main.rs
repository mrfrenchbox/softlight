//! Test-evening tool: checks real DMX hardware before the interface exists.
//!
//! ```text
//! sl-test decouvrir                      find Art-Net nodes on the network
//! sl-test canal --vers 2.0.0.10 --canal 1 --valeur 255
//! sl-test chenillard --vers diffusion --debut 1 --nombre 8
//! sl-test canal --sacn --univers 1 --canal 1 --valeur 255
//! ```
//!
//! Everything goes through the real output engine (`sl-engine`), at its
//! real rate, and the tool prints the engine's counters at the end.

// This program's job is to print to the terminal.
#![allow(clippy::print_stdout)]

mod discover;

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
const CHASE_STEP: Duration = Duration::from_millis(250);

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
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    if let Err(e) = ctrlc::set_handler(move || flag.store(true, Ordering::Release)) {
        println!("Ctrl+C ne pourra pas arrêter proprement ({e}) : attends la fin.");
    }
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

fn target(sortie: &Sortie) -> Result<Target, String> {
    if sortie.sacn {
        let universe = SacnUniverse::new(sortie.univers.unwrap_or(1)).map_err(|e| e.to_string())?;
        return Ok(Target::Sacn { universe, unicast: None });
    }
    let node = if sortie.vers == "diffusion" {
        Ipv4Addr::BROADCAST
    } else {
        sortie.vers.parse().map_err(|_| format!("« {} » n'est pas une adresse IP", sortie.vers))?
    };
    let port = PortAddress::new(sortie.univers.unwrap_or(0)).map_err(|e| e.to_string())?;
    Ok(Target::ArtNet { node, port })
}

/// A source id different at each run (sACN asks for one per sender).
fn random_id() -> [u8; 16] {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut id = [0u8; 16];
    id.copy_from_slice(&nanos.to_le_bytes());
    id
}
