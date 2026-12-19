//! The local door between softlight and the AI bridge: one connection
//! that works the same on Windows, Mac and Linux (the `interprocess`
//! library), open only to the user of the session.
//!
//! - Linux and Mac: a socket file in a folder of the user's own
//!   (`softlight` in `$XDG_RUNTIME_DIR`, else in `$TMPDIR`, which the Mac
//!   gives each user), made with rights 0700 and checked before use: it
//!   must belong to the user and be closed to everyone else, else nothing
//!   listens or connects there. On Linux the socket itself is also 0600.
//!   Never a shared `/tmp/softlight.sock`.
//! - Windows: a named pipe whose name holds the user's name, with an
//!   access list for its owner alone (`D:P(A;;GA;;;OW)`) and closed to the
//!   other computers of the network (the library's default).
//!
//! `listen` is called by softlight when « Autoriser l'IA » is ticked;
//! `connect` by `sl-mcp`. The listener accepts without waiting (its
//! caller looks every few milliseconds, to stop at once when asked); a
//! second softlight on the same session is told the door is taken.

use std::io;

use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{ListenerNonblockingMode, ListenerOptions};
pub use interprocess::local_socket::{Listener, Stream};

/// Where the door is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The user's own folder.
    #[cfg(unix)]
    dir: std::path::PathBuf,
    /// The socket file in it.
    #[cfg(unix)]
    socket: std::path::PathBuf,
    /// The pipe's name.
    #[cfg(windows)]
    pipe: String,
}

impl Place {
    /// The door of the user of this session.
    #[must_use]
    pub fn of_user() -> Self {
        #[cfg(unix)]
        {
            let from_env = |key: &str| std::env::var_os(key).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
            let base = from_env("XDG_RUNTIME_DIR").or_else(|| from_env("TMPDIR")).unwrap_or_else(std::env::temp_dir);
            Self::under(&base, "")
        }
        #[cfg(windows)]
        {
            let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
            Self { pipe: format!("softlight-ia-{user}") }
        }
    }

    /// A door in `base` (Linux and Mac: its `softlight` folder), told
    /// apart by `tag` (tests use their own).
    #[must_use]
    pub fn under(base: &std::path::Path, tag: &str) -> Self {
        #[cfg(unix)]
        {
            let dir = base.join("softlight");
            let socket = dir.join(format!("ia{tag}.sock"));
            Self { dir, socket }
        }
        #[cfg(windows)]
        {
            let _ = base;
            let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            Self { pipe: format!("softlight-ia-{user}{tag}") }
        }
    }

    /// Where it is, as the messages say it.
    #[must_use]
    pub fn describe(&self) -> String {
        #[cfg(unix)]
        {
            self.socket.display().to_string()
        }
        #[cfg(windows)]
        {
            format!(r"\\.\pipe\{}", self.pipe)
        }
    }

    fn name(&self) -> io::Result<interprocess::local_socket::Name<'_>> {
        #[cfg(unix)]
        {
            self.socket.as_path().to_fs_name::<interprocess::local_socket::GenericFilePath>()
        }
        #[cfg(windows)]
        {
            self.pipe.as_str().to_ns_name::<interprocess::local_socket::GenericNamespaced>()
        }
    }
}

/// Opens the door: accepts without waiting (`accept` answers
/// `WouldBlock` while nobody knocks). Refused when the user's folder is
/// not the user's alone, or when another softlight already listens.
pub fn listen(place: &Place) -> io::Result<Listener> {
    #[cfg(unix)]
    private_dir(&place.dir, true)?;
    if connect(place).is_ok() {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "une autre fenêtre softlight a déjà ouvert la porte de l'IA"));
    }
    let options = ListenerOptions::new().name(place.name()?).nonblocking(ListenerNonblockingMode::Accept);
    #[cfg(unix)]
    // Nobody answered: what is left is a socket file from a softlight
    // that ended without closing; it is replaced.
    let options = options.try_overwrite(true);
    #[cfg(target_os = "linux")]
    let options = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt;
        options.mode(0o600)
    };
    #[cfg(windows)]
    let options = {
        use interprocess::os::windows::local_socket::ListenerOptionsExt;
        use interprocess::os::windows::security_descriptor::SecurityDescriptor;
        // The pipe's owner (the user who opened softlight) and nobody else.
        options.security_descriptor(SecurityDescriptor::deserialize(widestring::u16cstr!("D:P(A;;GA;;;OW)"))?)
    };
    options.create_sync()
}

/// Knocks at the door (blocking reads and writes). Refused when the
/// user's folder is not the user's alone: what listens there could be
/// anyone.
pub fn connect(place: &Place) -> io::Result<Stream> {
    #[cfg(unix)]
    private_dir(&place.dir, false)?;
    Stream::connect(place.name()?)
}

/// The next knock, if any (`WouldBlock` while nobody knocks).
pub fn accept(listener: &Listener) -> io::Result<Stream> {
    listener.accept()
}

/// Makes reads and writes on `stream` return at once (`WouldBlock`)
/// instead of waiting, or wait again.
pub fn set_nonblocking(stream: &Stream, nonblocking: bool) -> io::Result<()> {
    stream.set_nonblocking(nonblocking)
}

/// Makes sure `dir` is a folder of the user's, closed to everyone else
/// (made so if `create` and it is missing; its rights narrowed if they
/// are wider). Anything else is refused: a folder someone else made, a
/// link, a file.
#[cfg(unix)]
fn private_dir(dir: &std::path::Path, create: bool) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    if create {
        match std::fs::DirBuilder::new().mode(0o700).create(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let meta = std::fs::symlink_metadata(dir)?;
    let refused = |why: &str| Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("{} {why} : porte de l'IA refusée", dir.display())));
    if !meta.is_dir() {
        return refused("n'est pas un dossier");
    }
    if meta.uid() != rustix::process::getuid().as_raw() {
        return refused("appartient à un autre utilisateur");
    }
    if meta.mode() & 0o077 != 0 {
        if !create {
            return refused("est ouvert à d'autres utilisateurs");
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    /// A fresh folder of the test's own.
    fn base(name: &str) -> std::path::PathBuf {
        let base = std::env::temp_dir().join(format!("sl-mcp-door-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        base
    }

    /// Accepts the next knock, within two seconds.
    fn accept(listener: &Listener) -> Stream {
        let started = Instant::now();
        loop {
            match super::accept(listener) {
                Ok(stream) => return stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && started.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => panic!("{e}"),
            }
        }
    }

    #[test]
    fn a_line_goes_through_the_door_and_back() {
        let place = Place::under(&base("aller-retour"), "-test-aller-retour");
        let listener = listen(&place).unwrap();
        let knocking = place.clone();
        let client = std::thread::spawn(move || {
            let mut stream = connect(&knocking).unwrap();
            stream.write_all(b"bonjour\n").unwrap();
            let mut answer = [0_u8; 6];
            stream.read_exact(&mut answer).unwrap();
            answer
        });
        let mut server = accept(&listener);
        let mut heard = [0_u8; 8];
        server.read_exact(&mut heard).unwrap();
        assert_eq!(&heard, b"bonjour\n");
        server.write_all(b"salut\n").unwrap();
        assert_eq!(&client.join().unwrap(), b"salut\n");
    }

    #[test]
    fn a_second_softlight_is_told_the_door_is_taken() {
        let place = Place::under(&base("deux"), "-test-deux");
        let _first = listen(&place).unwrap();
        let second = listen(&place).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
    }

    #[cfg(unix)]
    #[test]
    fn the_door_is_closed_to_other_users() {
        use std::os::unix::fs::PermissionsExt;
        let base = base("droits");
        let place = Place::under(&base, "-test-droits");
        let _listener = listen(&place).unwrap();
        let folder = std::fs::metadata(base.join("softlight")).unwrap().permissions().mode();
        assert_eq!(folder & 0o777, 0o700);
        #[cfg(target_os = "linux")]
        {
            let socket = std::fs::metadata(&place.socket).unwrap().permissions().mode();
            assert_eq!(socket & 0o077, 0, "socket {socket:o}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_open_to_others_is_refused_to_the_bridge_and_narrowed_by_softlight() {
        use std::os::unix::fs::PermissionsExt;
        let base = base("ouvert");
        let dir = base.join("softlight");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        let place = Place::under(&base, "-test-ouvert");
        let refused = connect(&place).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
        let _listener = listen(&place).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn a_socket_left_by_a_softlight_that_ended_is_replaced() {
        let place = Place::under(&base("reste"), "-test-reste");
        private_dir(&place.dir, true).unwrap();
        std::fs::write(&place.socket, b"").unwrap();
        assert!(listen(&place).is_ok());
    }

    #[test]
    fn nobody_listening_is_an_error_not_a_wait() {
        let place = Place::under(&base("personne"), "-test-personne");
        assert!(connect(&place).is_err());
    }
}
