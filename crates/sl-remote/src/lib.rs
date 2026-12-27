//! The phone remote: softlight serves a web page on the local network, a
//! phone opens it, types the six-digit code softlight shows, and can then
//! play the show. Nothing to install, nothing taken from the Internet: the
//! page and its script are inside the program.
//!
//! This crate knows nothing of the show. It answers browsers (`http`),
//! remembers who may enter (`pairing`), reads and checks what phones ask
//! (`messages`), runs the threads (`server`) and tells the local network
//! it is there (`announce`). Whoever owns the show
//! takes the `Event`s when it suits (softlight: at each tick of the light)
//! and publishes, as a text, what the phones must display. Neither side
//! ever waits for the other: queues are bounded and a slow phone is cut.
//!
//! Who may do what: only addresses of the local network are answered; a
//! phone that is not paired gets the page and nothing else; five wrong
//! codes close the door for a while. The connection is not encrypted (a
//! browser would refuse a home-made certificate): on a network shared with
//! strangers, keep the remote off.

mod announce;
mod http;
mod messages;
mod pairing;
mod server;

pub use messages::{Order, Target};
pub use pairing::{Phone, PhoneId};
pub use server::{Event, LinkId, PhoneRow, Server};

/// The port used unless the user chose another.
pub const DEFAULT_PORT: u16 = 8765;
