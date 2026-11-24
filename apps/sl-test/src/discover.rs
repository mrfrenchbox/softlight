//! Finds Art-Net nodes: broadcasts an ArtPoll and lists every reply.
//!
//! `sl-test decouvrir` runs it on the main thread, which blocks for the
//! listening time. Unlike softlight's own search
//! (`apps/softlight/src/discovery.rs`), it does not share port 6454: it
//! refuses to run while another program holds it.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use sl_dmx::artnet::ARTNET_PORT;
use sl_dmx::artpoll::{ART_POLL_LEN, parse_art_poll_reply, write_art_poll};

/// Largest UDP packet read.
const RECEIVE_BUFFER: usize = 1500;
/// How long one read waits before checking the time again.
const READ_STEP: Duration = Duration::from_millis(200);

/// Polls once, then prints each node that answers within `listen`;
/// `interface` is the address of the network card to use.
pub fn run(listen: Duration, interface: Option<Ipv4Addr>) -> Result<(), String> {
    let socket = UdpSocket::bind((interface.unwrap_or(Ipv4Addr::UNSPECIFIED), ARTNET_PORT)).map_err(|e| {
        format!("le port Art-Net 6454 est pris ({e}) : ferme les autres logiciels lumière et recommence")
    })?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket.set_read_timeout(Some(READ_STEP)).map_err(|e| e.to_string())?;
    let mut poll = [0u8; ART_POLL_LEN];
    write_art_poll(&mut poll);
    // The usual Art-Net networks: everything, and the 2.x.x.x range.
    for address in [Ipv4Addr::BROADCAST, Ipv4Addr::new(2, 255, 255, 255)] {
        if let Err(e) = socket.send_to(&poll, SocketAddrV4::new(address, ARTNET_PORT)) {
            println!("Envoi vers {address} impossible : {e}");
        }
    }
    println!("Recherche des nodes Art-Net pendant {} s…", listen.as_secs());
    let mut found = Vec::new();
    let mut buf = [0u8; RECEIVE_BUFFER];
    let start = Instant::now();
    while start.elapsed() < listen {
        let Ok((len, from)) = socket.recv_from(&mut buf) else { continue };
        let Ok(mut node) = parse_art_poll_reply(&buf[..len]) else { continue };
        // Some nodes report 0.0.0.0: the packet's sender is then the truth.
        if node.ip.is_unspecified()
            && let std::net::IpAddr::V4(sender) = from.ip()
        {
            node.ip = sender;
        }
        if found.iter().any(|n: &sl_dmx::artpoll::NodeInfo| n.ip == node.ip && n.outputs == node.outputs) {
            continue;
        }
        let universes: Vec<String> = node.outputs.iter().map(|p| p.value().to_string()).collect();
        println!("• {} — {} ({})", node.ip, node.short_name, node.long_name);
        println!("  univers de sortie : {}", if universes.is_empty() { "aucun".to_owned() } else { universes.join(", ") });
        if !node.report.is_empty() {
            println!("  état : {}", node.report);
        }
        found.push(node);
    }
    if found.is_empty() {
        println!("Aucun node n'a répondu. Vérifie le câble, l'adresse IP de l'ordinateur (même réseau que le node) et le pare-feu.");
    }
    Ok(())
}
